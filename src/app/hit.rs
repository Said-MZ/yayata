//! Clickable things and the screen map that finds them.
use ratatui::layout::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Add,
    Undo,
    Redo,
    Theme,
    Help,
    Quit,
}

/// Something clickable. `ui::draw` records the screen rect of each one every frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Tab(usize),
    NewTab,
    Handle(usize),
    Fold(usize),
    Check(usize),
    Text(usize),
    EditBtn(usize),
    /// The priority chip (or the dim flag when unset) of a row.
    PrioBtn(usize),
    /// The `⋯` button that opens a row's menu.
    MoreBtn(usize),
    /// The open row menu's popup, and one of its lines.
    MenuPopup,
    MenuItem(usize),
    /// The due date (or the dim clock when unset) of a row.
    DueBtn(usize),
    Del(usize),
    /// The open due prompt's row; a click in it keeps the prompt open.
    DuePrompt,
    /// A preset chip under the open due prompt.
    DuePreset(crate::due::Preset),
    /// A choice in the open priority picker: `None` clears the priority.
    PrioPick(Option<u8>),
    AddRow,
    Btn(Button),
    /// The countdown / date toggle in the list header.
    DueViewBtn,
    /// The Sort / lock pill in the list header.
    SortBtn,
    /// The open sort menu's popup (a click on it that misses a row keeps it open).
    SortMenu,
    /// A row of the open sort menu.
    SortRow(usize),
    ConfirmDelete,
    ConfirmCancel,
}

impl Target {
    /// Todo row this target belongs to (for row hover highlight).
    #[must_use]
    pub fn row(self) -> Option<usize> {
        match self {
            Target::Handle(i)
            | Target::Fold(i)
            | Target::Check(i)
            | Target::Text(i)
            | Target::EditBtn(i)
            | Target::PrioBtn(i)
            | Target::MoreBtn(i)
            | Target::DueBtn(i)
            | Target::Del(i) => Some(i),
            _ => None,
        }
    }
}

/// Rects of this frame's clickable things. Later entries win where rects overlap.
#[derive(Clone, Debug, Default)]
pub struct HitMap(Vec<(Rect, Target)>);

impl HitMap {
    #[must_use]
    pub fn at(&self, column: u16, row: u16) -> Option<Target> {
        self.0
            .iter()
            .rev()
            .find(|(r, _)| r.contains((column, row).into()))
            .map(|(_, t)| *t)
    }

    pub fn iter(&self) -> impl Iterator<Item = &(Rect, Target)> {
        self.0.iter()
    }
}

impl From<Vec<(Rect, Target)>> for HitMap {
    fn from(hits: Vec<(Rect, Target)>) -> Self {
        HitMap(hits)
    }
}
