//! Answers screen readers, through UI Automation. Both windows are painted, so
//! Windows itself finds nothing in them.
//!
//! Nothing happens until a program asks a window what is in it. From then on
//! the window looks after its messages whether there is something to tell. It
//! does so in a message of its own, so that typing goes on first.

mod element;
mod range;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use glide_core::access::{self, Change, Id, Role, SayKind, State, Tree, WINDOW};
use glide_core::placement::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, NotificationKind_ActionCompleted, NotificationKind_Other,
    NotificationProcessing_MostRecent, StructureChangeType_ChildrenInvalidated,
    UIA_AutomationFocusChangedEventId, UIA_SelectionItem_ElementSelectedEventId, UIA_Text_TextChangedEventId,
    UIA_Text_TextSelectionChangedEventId, UIA_ToggleToggleStatePropertyId, UIA_ValueValuePropertyId,
    UiaClientsAreListening, UiaRaiseAutomationEvent, UiaRaiseAutomationPropertyChangedEvent,
    UiaRaiseNotificationEvent, UiaRaiseStructureChangedEvent, UiaReturnRawElementProvider, UiaRootObjectId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, WM_APP, WM_DESTROY, WM_ERASEBKGND, WM_GETOBJECT, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT,
    WM_SETCURSOR,
};
use windows::core::BSTR;

use self::element::Element;
use crate::{launcher, options};

pub(crate) const WM_TELL: u32 = WM_APP + 8;
const WM_PRESS: u32 = WM_APP + 9;

/// What a client wants done.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    Press,
    Switch,
    Choose,
    Focus,
    /// Scrolls a row into view.
    Reveal,
    Write(String),
    /// Selects a part of the text.
    Mark(Range<usize>),
}

/// A window that can say what is in it.
pub(crate) trait Described {
    fn access(&self) -> &Access;

    fn describe(&self) -> Tree;

    /// False when that is not possible.
    fn act(&self, id: Id, act: Act) -> bool;

    /// Where a part of the text in the search line is.
    fn span(&self, _: Range<usize>) -> Rect {
        Rect::default()
    }

    /// The place in that text at a distance from the left edge.
    fn index_at(&self, _: i32) -> usize {
        0
    }
}

/// Hands the window with this handle to `act`, when it is one of this thread
/// and still there.
fn with<T>(window: isize, act: impl FnOnce(&dyn Described) -> T) -> Option<T> {
    let mut act = Some(act);
    let mut answer = None;
    let mut look = |it: &dyn Described| {
        if it.access().window.0 as isize == window && !it.access().is_gone.get() {
            answer = act.take().map(|act| act(it));
        }
    };

    launcher::with(|it| look(it));
    options::with_described(|it| look(it));
    answer
}

fn tree(window: isize) -> Option<Rc<Tree>> {
    with(window, |it| it.access().tree(it))
}

/// What a window keeps for its clients.
pub(crate) struct Access {
    window: HWND,
    /// Whether anyone has ever asked.
    is_asked: Cell<bool>,
    /// Whether a message to tell what is new is on its way.
    is_telling: Cell<bool>,
    /// What the window is like, until its next message.
    tree: RefCell<Option<Rc<Tree>>>,
    /// What its clients know.
    told: RefCell<Tree>,
    /// What a client pressed. That may open a menu or a window, and the client
    /// is not to wait for them.
    pressed: Cell<Option<Id>>,
    /// Whether the window is no more.
    is_gone: Cell<bool>,
}

impl Access {
    pub(crate) fn new(window: HWND) -> Self {
        Self {
            window,
            is_asked: Cell::new(false),
            is_telling: Cell::new(false),
            tree: RefCell::default(),
            told: RefCell::default(),
            pressed: Cell::new(None),
            is_gone: Cell::new(false),
        }
    }

    fn tree(&self, it: &dyn Described) -> Rc<Tree> {
        let known = self.tree.borrow().clone();
        known.unwrap_or_else(|| {
            let tree = Rc::new(it.describe());
            self.tree.replace(Some(tree.clone()));
            tree
        })
    }

    fn element(&self, id: Id) -> IRawElementProviderSimple {
        Element::new(self.window.0 as isize, id).into()
    }

    /// Takes the messages that are about screen readers.
    pub(crate) fn handle(
        &self,
        it: &dyn Described,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match message {
            WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
                if !self.is_asked.replace(true) {
                    self.look_again(0);
                }

                let root = self.element(WINDOW);
                // SAFETY: passes on what came in, with an object that counts
                // its references.
                return Some(unsafe { UiaReturnRawElementProvider(self.window, wparam, lparam, &root) });
            }
            WM_TELL => {
                self.is_telling.set(false);
                self.tell(it);
            }
            WM_PRESS => {
                if let Some(id) = self.pressed.take() {
                    it.act(id, Act::Press);
                }
            }
            WM_DESTROY if self.is_asked.replace(false) => {
                self.is_gone.set(true);
                // SAFETY: so Windows lets go of all objects of a window.
                unsafe { UiaReturnRawElementProvider(self.window, WPARAM(0), LPARAM(0), None) };
                return None;
            }
            _ => return None,
        }

        Some(LRESULT(0))
    }

    /// The window may not be like it was any more, after a message or after
    /// what a client did.
    pub(crate) fn look_again(&self, after: u32) {
        if !self.is_asked.get() {
            return;
        }

        self.tree.take();

        let is_telling = match after {
            WM_TELL | WM_GETOBJECT | WM_PAINT | WM_ERASEBKGND | WM_MOUSEMOVE | WM_NCHITTEST
            | WM_SETCURSOR => true,
            _ => self.is_telling.replace(true),
        };

        if !is_telling {
            self.post(WM_TELL);
        }
    }

    fn post(&self, message: u32) {
        // SAFETY: the message carries nothing.
        let _ = unsafe { PostMessageW(Some(self.window), message, WPARAM(0), LPARAM(0)) };
    }

    fn press(&self, id: Id) {
        self.pressed.set(Some(id));
        self.post(WM_PRESS);
    }

    fn tell(&self, it: &dyn Described) {
        // SAFETY: it only reads.
        if !unsafe { UiaClientsAreListening() }.as_bool() {
            self.told.take();
            return;
        }

        let tree = self.tree(it);
        let changes = access::changes(&mut self.told.borrow_mut(), &tree);

        for change in changes {
            if let Err(error) = self.raise(&tree, change) {
                crate::log::write(format_args!("a screen reader could not be told: {error}"));
            }
        }
    }

    fn raise(&self, tree: &Tree, change: Change) -> windows::core::Result<()> {
        // SAFETY: the objects count their references, and the texts are copied.
        unsafe {
            match change {
                Change::Focus(id) => {
                    let Some(part) = tree.find(id).filter(|part| part.role != Role::TextBox) else {
                        // Windows says so itself.
                        return Ok(());
                    };
                    let element = self.element(id);

                    if part.state == State::Chosen(true) {
                        UiaRaiseAutomationEvent(&element, UIA_SelectionItem_ElementSelectedEventId)?;
                    }

                    UiaRaiseAutomationEvent(&element, UIA_AutomationFocusChangedEventId)
                }
                Change::Structure => {
                    let mut ids = WINDOW;
                    let what = StructureChangeType_ChildrenInvalidated;
                    UiaRaiseStructureChangedEvent(&self.element(WINDOW), what, ids.as_mut_ptr(), 0)
                }
                Change::On(id, is_on) => {
                    let states = [!is_on, is_on].map(|is_on| VARIANT::from(i32::from(is_on)));
                    let [old, new] = &states;
                    let property = UIA_ToggleToggleStatePropertyId;
                    UiaRaiseAutomationPropertyChangedEvent(&self.element(id), property, old, new)
                }
                Change::Value(id, text) => {
                    let (old, new) = (VARIANT::default(), VARIANT::from(text.as_str()));
                    let property = UIA_ValueValuePropertyId;
                    UiaRaiseAutomationPropertyChangedEvent(&self.element(id), property, &old, &new)
                }
                Change::Typed | Change::Caret => {
                    let Some(line) = tree.parts.iter().find(|part| part.role == Role::Edit) else {
                        return Ok(());
                    };
                    let what = if change == Change::Typed {
                        UIA_Text_TextChangedEventId
                    } else {
                        UIA_Text_TextSelectionChangedEventId
                    };
                    UiaRaiseAutomationEvent(&self.element(line.id), what)
                }
                Change::Say(saying) => {
                    let from = if tree.find(saying.id).is_some() { saying.id } else { WINDOW };
                    let is_done = saying.kind == SayKind::Done;
                    let kind =
                        if is_done { NotificationKind_ActionCompleted } else { NotificationKind_Other };
                    // A newer text takes the place of one on the same matter
                    // that was not read yet.
                    let matter = BSTR::from(format!("Glide.{}.{}", saying.id[0], saying.id[1]));
                    let text = BSTR::from(saying.text.unwrap_or_default());
                    let how = NotificationProcessing_MostRecent;
                    UiaRaiseNotificationEvent(&self.element(from), kind, how, &text, &matter)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use glide_core::settings::Settings;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
        CoInitializeEx,
    };
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, WM_CLOSE, WM_KEYDOWN,
    };
    use windows::core::{Interface, Result};

    use super::*;

    fn next(from: u32, to: u32) -> Option<MSG> {
        let mut message = MSG::default();
        // SAFETY: the structure is a message.
        unsafe { PeekMessageW(&mut message, None, from, to, PM_REMOVE) }.as_bool().then_some(message)
    }

    #[test]
    fn nothing_is_done_before_someone_asks() {
        let it = launcher::tests::launcher(Settings::default());
        let tells = || std::iter::from_fn(|| next(WM_TELL, WM_TELL)).count();
        it.access.look_again(WM_KEYDOWN);
        assert_eq!((tells(), it.access.tree.borrow().is_none()), (0, true));

        // Then once for all that happens in the meantime.
        it.access.is_asked.set(true);
        it.access.look_again(WM_KEYDOWN);
        it.access.look_again(WM_KEYDOWN);
        assert_eq!(tells(), 1);
        it.access.handle(&it, WM_TELL, WPARAM(0), LPARAM(0));
        it.access.look_again(WM_TELL);
        it.access.look_again(WM_PAINT);
        assert_eq!(tells(), 0);
        it.access.look_again(WM_KEYDOWN);
        assert_eq!(tells(), 1);
    }

    fn string(text: &BSTR) -> String {
        String::from_utf16_lossy(text)
    }

    fn pattern<T: Interface>(element: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Result<T> {
        // SAFETY: the interface says itself whether it is there.
        unsafe { element.GetCurrentPattern(id)?.cast() }
    }

    /// What a screen reader does, on a thread of its own.
    fn read(window: isize) -> Result<()> {
        // SAFETY: the calls take objects that count their references.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let client: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // Otherwise each call would bring the window to the front first.
            client.SetAutoSetFocus(false)?;
            let everything = client.CreateTrueCondition()?;
            let children = |of: &IUIAutomationElement| -> Result<Vec<IUIAutomationElement>> {
                let found = of.FindAll(TreeScope_Children, &everything)?;
                (0..found.Length()?).map(|at| found.GetElement(at)).collect()
            };
            let known = |of: &[IUIAutomationElement]| -> Result<Vec<(String, UIA_CONTROLTYPE_ID)>> {
                of.iter().map(|it| Ok((string(&it.CurrentName()?), it.CurrentControlType()?))).collect()
            };

            let root = client.ElementFromHandle(HWND(window as *mut _))?;
            assert_eq!(known(std::slice::from_ref(&root))?, [("Glide".into(), UIA_WindowControlTypeId)]);
            let parts = children(&root)?;
            let expected = [
                ("Search files and apps".into(), UIA_EditControlTypeId),
                ("Options".into(), UIA_ButtonControlTypeId),
                ("Results".into(), UIA_ListControlTypeId),
            ];
            assert_eq!(known(&parts)?[..3], expected);
            assert_eq!(parts.len(), 4);
            let [edit, button, list, _] = &parts[..] else { unreachable!() };
            assert!(button.GetCurrentPattern(UIA_InvokePatternId).is_ok());
            assert!(!client.CompareElements(edit, button)?.as_bool());

            // The rows, those out of view too.
            let rows = children(list)?;
            assert_eq!(rows.len(), 20);
            let third: IUIAutomationElement8 = rows[2].cast()?;
            assert_eq!((third.CurrentPositionInSet()?, third.CurrentSizeOfSet()?), (3, 20));
            assert!(third.CurrentIsEnabled()?.as_bool() && !third.CurrentHasKeyboardFocus()?.as_bool());
            assert!(rows[12].CurrentIsOffscreen()?.as_bool());
            pattern::<IUIAutomationSelectionItemPattern>(&rows[12], UIA_SelectionItemPatternId)?.Select()?;
            assert!(!rows[12].CurrentIsOffscreen()?.as_bool());
            let list: IUIAutomationSelectionPattern = pattern(list, UIA_SelectionPatternId)?;
            let chosen = list.GetCurrentSelection()?;
            assert_eq!(chosen.Length()?, 1);
            assert!(client.CompareElements(&chosen.GetElement(0)?, &rows[12])?.as_bool());

            // The text: written, and read by word and character.
            let value: IUIAutomationValuePattern = pattern(edit, UIA_ValuePatternId)?;
            value.SetValue(&BSTR::from("one 😀 two"))?;
            assert_eq!(string(&value.CurrentValue()?), "one 😀 two");
            let text: IUIAutomationTextPattern = pattern(edit, UIA_TextPatternId)?;
            let whole = text.DocumentRange()?;
            assert_eq!(string(&whole.GetText(-1)?), "one 😀 two");
            let caret = text.GetSelection()?.GetElement(0)?;
            assert!(caret.GetText(-1)?.is_empty());
            let word = whole.Clone()?;
            word.ExpandToEnclosingUnit(TextUnit_Word)?;
            assert_eq!(string(&word.GetText(-1)?), "one ");
            assert_eq!(word.Move(TextUnit_Character, 4)?, 4);
            assert_eq!(string(&word.GetText(-1)?), "😀");
            let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
            assert_eq!(word.CompareEndpoints(start, &whole, start)?, 1);
            word.MoveEndpointByRange(end, &whole, end)?;
            assert_eq!(string(&word.GetText(-1)?), "😀 two");
            word.Select()?;
            assert!(text.GetSelection()?.GetElement(0)?.Compare(&word)?.as_bool());
            let found = whole.FindText(&BSTR::from("TWO"), false, true)?;
            assert_eq!(string(&found.GetText(-1)?), "two");

            // The rows were those of another text.
            let gone = |it: &IUIAutomationElement| it.CurrentName().map_err(|error| error.code().0 as u32);
            pattern::<IUIAutomationValuePattern>(edit, UIA_ValuePatternId)?.SetValue(&BSTR::from("1+2"))?;
            assert_eq!(gone(&rows[2]), Err(UIA_E_ELEMENTNOTAVAILABLE));
            assert_eq!(
                known(&children(&parts[2])?)?,
                [("3, Enter to copy".into(), UIA_ListItemControlTypeId)]
            );

            PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            let until = Instant::now() + Duration::from_secs(10);

            while gone(edit).is_ok() && Instant::now() < until {
                thread::sleep(Duration::from_millis(10));
            }

            assert_eq!(gone(edit), Err(UIA_E_ELEMENTNOTAVAILABLE));
        }

        Ok(())
    }

    #[test]
    fn a_client_reads_and_uses_a_window() {
        // SAFETY: the thread has not chosen its kind yet.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        let window = launcher::tests::installed().0 as isize;
        let client = thread::spawn(move || read(window));

        while !client.is_finished() {
            match next(0, 0) {
                // SAFETY: the message is one of this thread.
                Some(message) => unsafe {
                    DispatchMessageW(&message);
                },
                None => thread::sleep(Duration::from_millis(1)),
            }
        }

        client.join().unwrap().unwrap();
    }
}
