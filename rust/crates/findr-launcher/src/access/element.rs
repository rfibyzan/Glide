//! A part of a window as UI Automation sees it.

// The constants of UI Automation are not written in capitals.
#![allow(non_upper_case_globals)]

use std::ops::Range;

use findr_core::access::{Id, Part, Role, State, Tree, WINDOW};
use findr_core::placement::Rect;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BOOL, BSTR, Error, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement};

use super::range::TextRange;
use super::{Act, tree, with};
use crate::dialog::window_rect;

/// It only knows which part it is, and looks up the rest whenever it is asked.
/// `UseComThreading` has COM bring the calls to the thread of the window.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IRawElementProviderHwndOverride,
    IInvokeProvider,
    IToggleProvider,
    IValueProvider,
    ISelectionProvider,
    ISelectionItemProvider,
    IExpandCollapseProvider,
    IScrollItemProvider,
    ITextProvider,
    Agile = false
)]
pub(super) struct Element {
    window: isize,
    id: Id,
}

/// The window or the part is not there any more.
pub(super) fn gone() -> Error {
    HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into()
}

/// For a call that is fine and has nothing to give.
fn nothing() -> Error {
    Error::empty()
}

fn control_type(role: Role) -> UIA_CONTROLTYPE_ID {
    match role {
        Role::Window => UIA_WindowControlTypeId,
        Role::Edit | Role::TextBox => UIA_EditControlTypeId,
        Role::Text => UIA_TextControlTypeId,
        Role::Button => UIA_ButtonControlTypeId,
        Role::CheckBox => UIA_CheckBoxControlTypeId,
        Role::RadioButton => UIA_RadioButtonControlTypeId,
        Role::ComboBox => UIA_ComboBoxControlTypeId,
        Role::List => UIA_ListControlTypeId,
        Role::ListItem => UIA_ListItemControlTypeId,
        Role::Tab => UIA_TabControlTypeId,
        Role::TabItem => UIA_TabItemControlTypeId,
        Role::Group => UIA_GroupControlTypeId,
        Role::Image => UIA_ImageControlTypeId,
    }
}

/// An array of objects, for UI Automation to free.
pub(super) fn objects(items: &[IUnknown]) -> Result<*mut SAFEARRAY> {
    // SAFETY: the array has room for all of them, and takes a reference to each.
    unsafe {
        let array = SafeArrayCreateVector(VT_UNKNOWN, 0, items.len() as u32);

        for (at, item) in items.iter().enumerate() {
            SafeArrayPutElement(array, &(at as i32), item.as_raw())?;
        }

        Ok(array)
    }
}

/// Where a part of a window is on screen, or nowhere when it is not in view.
pub(super) fn on_screen(window: isize, area: Rect) -> UiaRect {
    let mut corner = POINT { x: area.left, y: area.top };
    // SAFETY: a window that is gone makes the call fail.
    let _ = unsafe { ClientToScreen(HWND(window as *mut _), &mut corner) };
    UiaRect {
        left: corner.x.into(),
        top: corner.y.into(),
        width: area.width().into(),
        height: area.height().into(),
    }
}

/// The other way round.
fn in_window(window: isize, x: f64, y: f64) -> (i32, i32) {
    let mut at = POINT { x: x as i32, y: y as i32 };
    // SAFETY: as above.
    let _ = unsafe { ScreenToClient(HWND(window as *mut _), &mut at) };
    (at.x, at.y)
}

impl Element {
    pub(super) fn new(window: isize, id: Id) -> Self {
        Self { window, id }
    }

    fn other(&self, id: Id) -> Self {
        Self::new(self.window, id)
    }

    /// Reads something of the part.
    fn read<T>(&self, read: impl FnOnce(&Tree, &Part) -> T) -> Result<T> {
        let tree = tree(self.window).ok_or_else(gone)?;
        let part = tree.find(self.id).ok_or_else(gone)?;
        Ok(read(&tree, part))
    }

    fn act(&self, act: Act) -> Result<()> {
        self.read(|_, _| ())?;
        let is_done = with(self.window, |it| {
            let is_done = it.act(self.id, act);
            it.access().look_again(0);
            is_done
        });

        match is_done {
            Some(true) => Ok(()),
            Some(false) => Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into()),
            None => Err(gone()),
        }
    }

    /// Later, when the client has its answer.
    fn press(&self) -> Result<()> {
        if !self.read(|_, part| part.is_enabled)? {
            return Err(HRESULT(UIA_E_ELEMENTNOTENABLED as i32).into());
        }

        with(self.window, |it| it.access().press(self.id)).ok_or_else(gone)
    }

    fn range(&self, range: Range<usize>) -> ITextRangeProvider {
        TextRange::new(self.window, self.id, range).into()
    }
}

impl IRawElementProviderSimple_Impl for Element_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        let options = ProviderOptions_ServerSideProvider
            | ProviderOptions_UseComThreading
            // Windows would add a title bar with four buttons at places where
            // there are none.
            | ProviderOptions_RefuseNonClientSupport;
        let is_box = self.read(|_, part| part.role == Role::TextBox).unwrap_or_default();
        Ok(if is_box { options | ProviderOptions_OverrideProvider } else { options })
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let has_it = self.read(|_, part| match pattern {
            UIA_InvokePatternId => part.takes_press && part.role != Role::ComboBox,
            UIA_ExpandCollapsePatternId => part.role == Role::ComboBox,
            UIA_TogglePatternId => matches!(part.state, State::On(_)),
            UIA_SelectionItemPatternId => matches!(part.state, State::Chosen(_)),
            UIA_ValuePatternId => matches!(part.state, State::Value(_)),
            UIA_SelectionPatternId => matches!(part.role, Role::List | Role::Tab),
            UIA_ScrollItemPatternId => part.role == Role::ListItem,
            UIA_TextPatternId => part.role == Role::Edit,
            _ => false,
        })?;

        if has_it { Ok(self.other(self.id).into()) } else { Err(nothing()) }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.read(|tree, part| {
            // A text box of Windows says the rest itself.
            let is_ours = part.role != Role::TextBox;

            match property {
                UIA_NamePropertyId => VARIANT::from(part.name.as_str()),
                UIA_HelpTextPropertyId if !part.help.is_empty() => VARIANT::from(part.help.as_str()),
                UIA_ControlTypePropertyId if is_ours => VARIANT::from(control_type(part.role).0),
                UIA_IsEnabledPropertyId if is_ours => VARIANT::from(part.is_enabled),
                UIA_IsOffscreenPropertyId if is_ours => VARIANT::from(!part.is_in_view),
                UIA_IsKeyboardFocusablePropertyId if is_ours => VARIANT::from(part.takes_focus),
                UIA_HasKeyboardFocusPropertyId if is_ours => VARIANT::from(tree.focus == Some(part.id)),
                UIA_PositionInSetPropertyId | UIA_SizeOfSetPropertyId => {
                    let is_place = property == UIA_PositionInSetPropertyId;
                    let number = part.place.map(|(at, of)| if is_place { at } else { of });
                    number.map(VARIANT::from).unwrap_or_default()
                }
                _ => VARIANT::default(),
            }
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        let window = match self.read(|_, part| part.role)? {
            Role::Window => self.window,
            Role::TextBox => self.read(|_, part| part.window)?,
            _ => return Err(nothing()),
        };
        // SAFETY: a window that is gone makes the call fail.
        unsafe { UiaHostProviderFromHwnd(HWND(window as *mut _)) }
    }
}

impl IRawElementProviderFragment_Impl for Element_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let to = self.read(|tree, part| {
            let beside = |by: isize| {
                let around: Vec<Id> = tree.children(part.parent).map(|part| part.id).collect();
                let here = around.iter().position(|&id| id == part.id)?;
                around.get(here.checked_add_signed(by)?).copied()
            };

            match direction {
                NavigateDirection_FirstChild => tree.children(part.id).next().map(|part| part.id),
                NavigateDirection_LastChild => tree.children(part.id).next_back().map(|part| part.id),
                _ if part.id == WINDOW => None,
                NavigateDirection_Parent => Some(part.parent),
                NavigateDirection_NextSibling => beside(1),
                NavigateDirection_PreviousSibling => beside(-1),
                _ => None,
            }
        })?;
        to.map(|id| self.other(id).into()).ok_or_else(nothing)
    }

    /// Those of Windows' own windows come from Windows.
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        if self.id == WINDOW || self.read(|_, part| part.role == Role::TextBox)? {
            return Err(nothing());
        }

        let [a, b, c] = self.id;
        let ids = [UiaAppendRuntimeId as i32, a, b, c];

        // SAFETY: the array has room for all of them, and copies each.
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, ids.len() as u32);

            for (at, id) in ids.iter().enumerate() {
                SafeArrayPutElement(array, &(at as i32), std::ptr::from_ref(id).cast())?;
            }

            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (role, window) = self.read(|_, part| (part.role, part.window))?;

        if role == Role::TextBox {
            let area = window_rect(HWND(window as *mut _)).ok_or_else(gone)?;
            return Ok(UiaRect {
                left: area.left.into(),
                top: area.top.into(),
                width: area.width().into(),
                height: area.height().into(),
            });
        }

        self.read(
            |_, part| {
                if part.is_in_view { on_screen(self.window, part.area) } else { UiaRect::default() }
            },
        )
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Err(nothing())
    }

    fn SetFocus(&self) -> Result<()> {
        self.act(Act::Focus)
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.other(WINDOW).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Element_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let at = in_window(self.window, x, y);
        let id = self.read(|tree, _| tree.at(at).map(|part| part.id))?;
        id.map(|id| self.other(id).into()).ok_or_else(nothing)
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        self.read(|tree, _| tree.focus)?.map(|id| self.other(id).into()).ok_or_else(nothing)
    }
}

impl IRawElementProviderHwndOverride_Impl for Element_Impl {
    fn GetOverrideProviderForHwnd(&self, window: HWND) -> Result<IRawElementProviderSimple> {
        let is_it = |part: &&Part| part.role == Role::TextBox && part.window == window.0 as isize;
        let id = self.read(|tree, _| tree.parts.iter().find(is_it).map(|part| part.id))?;
        id.map(|id| self.other(id).into()).ok_or_else(nothing)
    }
}

impl IInvokeProvider_Impl for Element_Impl {
    fn Invoke(&self) -> Result<()> {
        self.press()
    }
}

impl IToggleProvider_Impl for Element_Impl {
    fn Toggle(&self) -> Result<()> {
        self.act(Act::Switch)
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        self.read(|_, part| if part.state == State::On(true) { ToggleState_On } else { ToggleState_Off })
    }
}

impl IValueProvider_Impl for Element_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        // SAFETY: UI Automation hands in a text that ends.
        let text = if value.is_null() { String::new() } else { unsafe { value.to_string()? } };
        self.act(Act::Write(text))
    }

    fn Value(&self) -> Result<BSTR> {
        self.read(|_, part| match &part.state {
            State::Value(text) => BSTR::from(text.as_str()),
            _ => BSTR::new(),
        })
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        self.read(|_, part| (part.role != Role::Edit).into())
    }
}

impl ISelectionProvider_Impl for Element_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let is_chosen = |part: &&Part| part.state == State::Chosen(true);
        let chosen = self.read(|tree, part| tree.children(part.id).find(is_chosen).map(|part| part.id))?;
        let chosen: Vec<IUnknown> = chosen.iter().map(|&id| self.other(id).into()).collect();
        objects(&chosen)
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(true.into())
    }
}

impl ISelectionItemProvider_Impl for Element_Impl {
    fn Select(&self) -> Result<()> {
        self.act(Act::Choose)
    }

    fn AddToSelection(&self) -> Result<()> {
        self.Select()
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        self.read(|_, part| (part.state == State::Chosen(true)).into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        let parent = self.read(|tree, part| {
            let is_list = |it: &&Part| matches!(it.role, Role::List | Role::Tab);
            tree.find(part.parent).filter(is_list).map(|part| part.id)
        })?;
        parent.map(|id| self.other(id).into()).ok_or_else(nothing)
    }
}

impl IExpandCollapseProvider_Impl for Element_Impl {
    fn Expand(&self) -> Result<()> {
        self.press()
    }

    /// While the menu is open, it has the keyboard, and Esc closes it.
    fn Collapse(&self) -> Result<()> {
        Ok(())
    }

    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        Ok(ExpandCollapseState_Collapsed)
    }
}

impl IScrollItemProvider_Impl for Element_Impl {
    fn ScrollIntoView(&self) -> Result<()> {
        self.act(Act::Reveal)
    }
}

impl ITextProvider_Impl for Element_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let chosen = self.read(|tree, _| {
            let line = tree.line.clone().unwrap_or_default();
            line.caret.min(line.anchor)..line.caret.max(line.anchor)
        })?;
        objects(&[self.range(chosen).into()])
    }

    fn GetVisibleRanges(&self) -> Result<*mut SAFEARRAY> {
        objects(&[self.DocumentRange()?.into()])
    }

    fn RangeFromChild(&self, _: Ref<IRawElementProviderSimple>) -> Result<ITextRangeProvider> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }

    fn RangeFromPoint(&self, point: &UiaPoint) -> Result<ITextRangeProvider> {
        let (x, _) = in_window(self.window, point.x, point.y);
        let at = with(self.window, |it| it.index_at(x)).ok_or_else(gone)?;
        Ok(self.range(at..at))
    }

    fn DocumentRange(&self) -> Result<ITextRangeProvider> {
        let length = self.read(|tree, _| tree.line.as_ref().map_or(0, |line| line.text.len()))?;
        Ok(self.range(0..length))
    }

    fn SupportedTextSelection(&self) -> Result<SupportedTextSelection> {
        Ok(SupportedTextSelection_Single)
    }
}
