//! A piece of the text in the search line, which a screen reader moves along to
//! read by character or word.

// The constants of UI Automation are not written in capitals.
#![allow(non_upper_case_globals)]

use std::cmp::Ordering;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use glide_core::access::Id;
use glide_core::reading::{self, Unit};
use glide_core::text;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_R8};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BOOL, BSTR, Error, HRESULT, Interface, Ref, Result, implement};

use super::element::{Element, gone, objects, on_screen};
use super::{Act, tree, with};

/// The two ends are atomic only because the crate wants every object to be fit
/// for several threads. All calls come on the one of the window.
#[implement(ITextRangeProvider, Agile = false)]
pub(super) struct TextRange {
    window: isize,
    id: Id,
    start: AtomicUsize,
    end: AtomicUsize,
}

fn unit_of(unit: TextUnit) -> Unit {
    match unit {
        TextUnit_Character => Unit::Character,
        TextUnit_Word => Unit::Word,
        // There is one line, all of one format.
        _ => Unit::All,
    }
}

impl TextRange {
    pub(super) fn new(window: isize, id: Id, range: Range<usize>) -> Self {
        Self { window, id, start: AtomicUsize::new(range.start), end: AtomicUsize::new(range.end) }
    }

    /// The text as it is now.
    fn text(&self) -> Result<Vec<u16>> {
        let tree = tree(self.window).ok_or_else(gone)?;
        Ok(tree.line.clone().ok_or_else(gone)?.text)
    }

    /// The range. The text may have become shorter since it was made.
    fn range(&self, length: usize) -> Range<usize> {
        let end = self.end.load(Relaxed).min(length);
        self.start.load(Relaxed).min(end)..end
    }

    fn set(&self, range: Range<usize>) {
        self.start.store(range.start, Relaxed);
        self.end.store(range.end, Relaxed);
    }

    /// One end goes somewhere, and takes the other along when it passes it.
    fn set_end(&self, which: TextPatternRangeEndpoint, to: usize, range: Range<usize>) {
        self.set(if which == TextPatternRangeEndpoint_Start {
            to..range.end.max(to)
        } else {
            range.start.min(to)..to
        });
    }
}

/// The end of another range of ours.
fn end_of(range: Ref<ITextRangeProvider>, which: TextPatternRangeEndpoint) -> Result<usize> {
    let other = range.ok()?.cast_object_ref::<TextRange>()?;
    let end = if which == TextPatternRangeEndpoint_Start { &other.start } else { &other.end };
    Ok(end.load(Relaxed))
}

impl ITextRangeProvider_Impl for TextRange_Impl {
    fn Clone(&self) -> Result<ITextRangeProvider> {
        let range = self.range(usize::MAX);
        Ok(TextRange::new(self.window, self.id, range).into())
    }

    fn Compare(&self, other: Ref<ITextRangeProvider>) -> Result<BOOL> {
        let other = other.ok()?.cast_object_ref::<TextRange>()?;
        let is_same = self.window == other.window && self.range(usize::MAX) == other.range(usize::MAX);
        Ok(is_same.into())
    }

    fn CompareEndpoints(
        &self,
        which: TextPatternRangeEndpoint,
        other: Ref<ITextRangeProvider>,
        of_other: TextPatternRangeEndpoint,
    ) -> Result<i32> {
        let end = if which == TextPatternRangeEndpoint_Start { &self.start } else { &self.end };
        Ok(match end.load(Relaxed).cmp(&end_of(other, of_other)?) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        })
    }

    fn ExpandToEnclosingUnit(&self, unit: TextUnit) -> Result<()> {
        let text = self.text()?;
        let start = self.range(text.len()).start;
        self.set(reading::around(&text, start, unit_of(unit)));
        Ok(())
    }

    fn FindAttribute(&self, _: UIA_TEXTATTRIBUTE_ID, _: &VARIANT, _: BOOL) -> Result<ITextRangeProvider> {
        Err(Error::empty())
    }

    fn FindText(&self, wanted: &BSTR, is_back: BOOL, ignores_case: BOOL) -> Result<ITextRangeProvider> {
        let text = self.text()?;
        let range = self.range(text.len());
        let is_it = |piece: &[u16]| match ignores_case.as_bool() {
            true => {
                let [piece, wanted] = [piece, wanted].map(String::from_utf16_lossy);
                text::eq_ignore_case(&piece, &wanted)
            }
            false => *piece == **wanted,
        };

        if wanted.is_empty() {
            return Err(E_INVALIDARG.into());
        }

        let mut places = text[range.clone()].windows(wanted.len());
        let found = if is_back.as_bool() { places.rposition(is_it) } else { places.position(is_it) };
        let start = range.start + found.ok_or_else(Error::empty)?;
        Ok(TextRange::new(self.window, self.id, start..start + wanted.len()).into())
    }

    fn GetAttributeValue(&self, _: UIA_TEXTATTRIBUTE_ID) -> Result<VARIANT> {
        // SAFETY: the object is a constant of UI Automation.
        Ok(VARIANT::from(unsafe { UiaGetReservedNotSupportedValue()? }))
    }

    fn GetBoundingRectangles(&self) -> Result<*mut SAFEARRAY> {
        let range = self.range(self.text()?.len());
        let mut sides = Vec::new();

        if !range.is_empty() {
            let area = with(self.window, |it| it.span(range)).ok_or_else(gone)?;
            let UiaRect { left, top, width, height } = on_screen(self.window, area);
            sides.extend([left, top, width, height]);
        }

        // SAFETY: the array has room for all of them, and copies each.
        unsafe {
            let array = SafeArrayCreateVector(VT_R8, 0, sides.len() as u32);

            for (at, side) in sides.iter().enumerate() {
                SafeArrayPutElement(array, &(at as i32), std::ptr::from_ref(side).cast())?;
            }

            Ok(array)
        }
    }

    fn GetEnclosingElement(&self) -> Result<IRawElementProviderSimple> {
        Ok(Element::new(self.window, self.id).into())
    }

    fn GetText(&self, most: i32) -> Result<BSTR> {
        let text = self.text()?;
        let text = &text[self.range(text.len())];
        let most = usize::try_from(most).unwrap_or(usize::MAX).min(text.len());
        Ok(BSTR::from_wide(&text[..most]))
    }

    fn Move(&self, unit: TextUnit, count: i32) -> Result<i32> {
        let text = self.text()?;
        let (range, made) = reading::moved(&text, self.range(text.len()), unit_of(unit), count);
        self.set(range);
        Ok(made)
    }

    fn MoveEndpointByUnit(&self, which: TextPatternRangeEndpoint, unit: TextUnit, count: i32) -> Result<i32> {
        let text = self.text()?;
        let range = self.range(text.len());
        let from = if which == TextPatternRangeEndpoint_Start { range.start } else { range.end };
        let (to, made) = reading::step(&text, from, unit_of(unit), count);
        self.set_end(which, to, range);
        Ok(made)
    }

    fn MoveEndpointByRange(
        &self,
        which: TextPatternRangeEndpoint,
        other: Ref<ITextRangeProvider>,
        of_other: TextPatternRangeEndpoint,
    ) -> Result<()> {
        let to = end_of(other, of_other)?;
        self.set_end(which, to, self.range(usize::MAX));
        Ok(())
    }

    fn Select(&self) -> Result<()> {
        let range = self.range(self.text()?.len());
        with(self.window, |it| {
            it.act(self.id, Act::Mark(range));
            it.access().look_again(0);
        })
        .ok_or_else(gone)
    }

    fn AddToSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(HRESULT(UIA_E_INVALIDOPERATION as i32).into())
    }

    fn ScrollIntoView(&self, _: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetChildren(&self) -> Result<*mut SAFEARRAY> {
        objects(&[])
    }
}
