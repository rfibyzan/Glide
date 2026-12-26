//! What a screen reader can know of a window: its parts with their names and
//! states, and what has changed since it was last told.

use crate::placement::Rect;

/// The number of a part. It stays the same as long as the part is the same
/// thing.
pub type Id = [i32; 3];

/// The window itself.
pub const WINDOW: Id = [0; 3];

/// What a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Window,
    /// The search line.
    Edit,
    Text,
    Button,
    CheckBox,
    RadioButton,
    ComboBox,
    List,
    ListItem,
    Tab,
    TabItem,
    Group,
    Image,
    /// A text box of Windows, which speaks for itself but for its name.
    TextBox,
}

/// What a part says of itself besides its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    None,
    /// A switch, or a button that stays down.
    On(bool),
    /// One of several, of which one is chosen.
    Chosen(bool),
    /// What was chosen or typed.
    Value(String),
}

/// Something in a window that a screen reader can find.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub id: Id,
    pub parent: Id,
    pub role: Role,
    pub name: String,
    pub help: String,
    /// Where it is in the window.
    pub area: Rect,
    pub state: State,
    /// Which one of how many, from 1.
    pub place: Option<(i32, i32)>,
    pub is_enabled: bool,
    /// False for a row that a list has to be scrolled to.
    pub is_in_view: bool,
    pub takes_focus: bool,
    /// Whether a press does something: opens a result, or what a button says.
    pub takes_press: bool,
    /// The handle of a text box of Windows.
    pub window: isize,
}

impl Part {
    pub fn new(id: Id, parent: Id, role: Role, name: impl Into<String>, area: Rect) -> Self {
        Self {
            id,
            parent,
            role,
            name: name.into(),
            help: String::new(),
            area,
            state: State::None,
            place: None,
            is_enabled: true,
            is_in_view: true,
            takes_focus: false,
            takes_press: false,
            window: 0,
        }
    }
}

/// The text of the search line, with its caret and the other end of its
/// selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub text: Vec<u16>,
    pub caret: usize,
    pub anchor: usize,
}

/// When a text is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SayKind {
    /// When it is there, and when it changes.
    News,
    /// When it changes.
    State,
    /// Like news: something was done.
    Done,
    /// Not at all: the focus says it already.
    Quiet,
}

/// A text to tell. None while it is not known yet, and empty when there is
/// nothing to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saying {
    pub id: Id,
    pub text: Option<String>,
    pub kind: SayKind,
}

/// All that a screen reader can know of a window. The window comes first, and
/// every part after the one it is in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub parts: Vec<Part>,
    /// What has the keyboard, if the window does.
    pub focus: Option<Id>,
    pub line: Option<Line>,
    pub says: Vec<Saying>,
}

impl Tree {
    pub fn find(&self, id: Id) -> Option<&Part> {
        self.parts.iter().find(|part| part.id == id)
    }

    pub fn children(&self, id: Id) -> impl DoubleEndedIterator<Item = &Part> {
        self.parts.iter().filter(move |part| part.parent == id && part.id != WINDOW)
    }

    /// The innermost part at a place in the window.
    pub fn at(&self, place: (i32, i32)) -> Option<&Part> {
        self.parts.iter().rfind(|part| part.is_in_view && part.area.contains(place))
    }
}

/// Something to tell a screen reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Focus(Id),
    /// There are other parts than before.
    Structure,
    On(Id, bool),
    Value(Id, String),
    /// The text of the search line.
    Typed,
    /// The caret or the selection in it.
    Caret,
    Say(Saying),
}

/// What to tell of a window that is like `now`, to someone who knows `told`.
/// After this they know. Without the keyboard a window tells nothing, and
/// starts anew when it has it again.
pub fn changes(told: &mut Tree, now: &Tree) -> Vec<Change> {
    let Some(focus) = now.focus else {
        *told = Tree::default();
        return Vec::new();
    };

    let before = std::mem::replace(told, now.clone());
    let mut changes = Vec::new();
    let ids = |tree: &Tree| tree.parts.iter().map(|part| part.id).collect::<Vec<_>>();

    if !before.parts.is_empty() && ids(&before) != ids(now) {
        changes.push(Change::Structure);
    }

    for Part { id, state, .. } in &now.parts {
        let change = match state {
            State::On(is_on) => Change::On(*id, *is_on),
            State::Value(text) => Change::Value(*id, text.clone()),
            _ => continue,
        };

        if before.find(*id).is_some_and(|old| old.state != *state) {
            changes.push(change);
        }
    }

    if before.focus != Some(focus) {
        changes.push(Change::Focus(focus));
    }

    if let (Some(line), Some(next)) = (&before.line, &now.line) {
        if line.text != next.text {
            changes.push(Change::Typed);
        }

        if line != next {
            changes.push(Change::Caret);
        }
    }

    for saying in &mut told.says {
        let old = before.says.iter().find(|old| old.id == saying.id).and_then(|old| old.text.as_ref());
        let is_told = match saying.kind {
            SayKind::News | SayKind::Done => true,
            SayKind::State => old.is_some(),
            SayKind::Quiet => false,
        };

        if saying.text.is_none() {
            saying.text = old.cloned();
        } else if is_told
            && saying.text.as_ref() != old
            && saying.text.as_ref().is_some_and(|it| !it.is_empty())
        {
            changes.push(Change::Say(saying.clone()));
        }
    }

    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Id = [1, 0, 0];
    const BOX: Id = [2, 0, 0];
    const NEWS: Id = [3, 0, 0];

    fn part(id: Id, state: State) -> Part {
        Part { state, ..Part::new(id, WINDOW, Role::Button, "", Rect::default()) }
    }

    fn window(focus: Option<Id>, parts: &[Part]) -> Tree {
        let parts = [&[part(WINDOW, State::None)], parts].concat();
        Tree { parts, focus, ..Tree::default() }
    }

    fn says(text: Option<&str>, kind: SayKind) -> Tree {
        let says = vec![Saying { id: NEWS, text: text.map(str::to_owned), kind }];
        Tree { says, ..window(Some(FIELD), &[]) }
    }

    /// What is told of one description after another.
    fn tell(trees: &[Tree]) -> Vec<Vec<Change>> {
        let mut told = Tree::default();
        trees.iter().map(|tree| changes(&mut told, tree)).collect()
    }

    fn said(trees: &[Tree]) -> Vec<String> {
        let text = |changes: Vec<Change>| {
            changes.into_iter().find_map(|change| match change {
                Change::Say(saying) => saying.text,
                _ => None,
            })
        };
        tell(trees).into_iter().map(|changes| text(changes).unwrap_or_default()).collect()
    }

    #[test]
    fn a_focus_is_told_once() {
        let at = |focus| window(Some(focus), &[part(FIELD, State::None), part(BOX, State::None)]);
        assert_eq!(
            tell(&[at(FIELD), at(FIELD), at(BOX)]),
            [vec![Change::Focus(FIELD)], vec![], vec![Change::Focus(BOX)]]
        );
    }

    #[test]
    fn without_the_keyboard_all_is_forgotten() {
        let here = window(Some(FIELD), &[part(FIELD, State::On(true))]);
        let away = window(None, &[part(FIELD, State::On(false))]);
        assert_eq!(tell(&[here.clone(), away, here])[1..], [vec![], vec![Change::Focus(FIELD)]]);
    }

    #[test]
    fn states_are_told_by_number() {
        let now = |is_on, value: &str| {
            window(Some(FIELD), &[part(FIELD, State::On(is_on)), part(BOX, State::Value(value.into()))])
        };
        assert_eq!(
            tell(&[now(false, "a"), now(true, "a"), now(true, "b")])[1..],
            [vec![Change::On(FIELD, true)], vec![Change::Value(BOX, "b".into())]]
        );
    }

    #[test]
    fn other_parts_are_told_once_and_their_states_not() {
        let one = window(Some(FIELD), &[part(FIELD, State::None)]);
        let two = window(Some(FIELD), &[part(FIELD, State::None), part(BOX, State::On(true))]);
        assert_eq!(tell(&[one, two.clone(), two])[1..], [vec![Change::Structure], vec![]]);
    }

    #[test]
    fn the_text_and_its_caret() {
        let now = |text: &str, caret, anchor| {
            let line = Line { text: text.encode_utf16().collect(), caret, anchor };
            Tree { line: Some(line), ..window(Some(FIELD), &[]) }
        };
        assert_eq!(
            tell(&[now("", 0, 0), now("a", 1, 1), now("a", 0, 0), now("a", 0, 1)]),
            [
                vec![Change::Focus(FIELD)],
                vec![Change::Typed, Change::Caret],
                vec![Change::Caret],
                vec![Change::Caret]
            ]
        );
    }

    #[test]
    fn news_is_told_when_it_comes_and_a_state_when_it_changes() {
        let told = |kind| said(&["a", "a", "b", ""].map(|text| says(Some(text), kind)));
        assert_eq!(told(SayKind::News), ["a", "", "b", ""]);
        assert_eq!(told(SayKind::State), ["", "", "b", ""]);
    }

    #[test]
    fn a_text_that_is_not_known_yet_keeps_the_one_before() {
        let texts = [None, Some("a"), None, Some("a"), None, Some("b")];
        assert_eq!(said(&texts.map(|text| says(text, SayKind::News))), ["", "a", "", "", "", "b"]);
    }

    #[test]
    fn what_is_quiet_is_known_but_not_told() {
        let steps =
            [("a", SayKind::State), ("b", SayKind::Quiet), ("b", SayKind::State), ("c", SayKind::State)];
        assert_eq!(said(&steps.map(|(text, kind)| says(Some(text), kind))), ["", "", "", "c"]);
    }

    #[test]
    fn what_is_gone_is_told_again_when_it_is_back() {
        let done = says(Some("a"), SayKind::Done);
        assert_eq!(said(&[done.clone(), window(Some(FIELD), &[]), done]), ["a", "", "a"]);
    }

    #[test]
    fn a_tree_knows_who_belongs_where() {
        let part = |id, parent, area| Part::new(id, parent, Role::Text, "", area);
        let whole = Rect::at(0, 0, 30, 30);
        let hidden = Part { is_in_view: false, ..part(NEWS, WINDOW, whole) };
        let parts = [part(FIELD, WINDOW, whole), part(BOX, FIELD, Rect::at(10, 10, 10, 10)), hidden];
        let tree = window(None, &parts);

        let children = |id| tree.children(id).map(|part| part.id).collect::<Vec<_>>();
        assert_eq!((children(WINDOW), children(FIELD)), (vec![FIELD, NEWS], vec![BOX]));
        assert_eq!(
            [(15, 15), (5, 5), (50, 50)].map(|at| tree.at(at).map(|part| part.id)),
            [Some(BOX), Some(FIELD), None]
        );
        assert!(tree.find([9, 9, 9]).is_none());
    }
}
