//! Screen-reader support for the canvas UI.
//!
//! macroquad draws every control into a GL canvas, so assistive technology sees
//! nothing on its own. This module publishes an AccessKit tree describing the
//! current screen and turns assistive actions back into the same commands the
//! keyboard uses. No chess rules live here: legality still comes from shakmaty
//! through [`crate::game::Game`].

#[cfg(target_os = "macos")]
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
use accesskit::DeactivationHandler;
use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Role, TreeId, TreeInfo,
    TreeUpdate,
};
use macroquad::miniquad::window::schedule_update;
use shakmaty::{Color, File, Rank, Role as PieceRole, Square};

const ROOT: u64 = 1;
const PROMPT: u64 = 10;
const STATUS: u64 = 11;
const HINT: u64 = 12;
const GRID: u64 = 13;
const RESTART: u64 = 14;
const PROMOTION_GROUP: u64 = 15;
const PROMOTION_CANCEL: u64 = 16;
const SQUARE_BASE: u64 = 100;
const PROMOTION_BASE: u64 = 200;
const NAV_GROUP: u64 = 290;
const PUZZLE_GROUP: u64 = 295;
const MENU_GROUP: u64 = 296;
const NAV_BASE: u64 = 300;
const PUZZLE_BASE: u64 = 310;
const MENU_BASE: u64 = 320;

/// Combines a snapshot generation with a local node number so actions resolved
/// from an older tree can be rejected when they reach the action handler.
fn tagged_id(epoch: u64, local: u64) -> NodeId {
    NodeId(((epoch & 0xFFFF_FFFF) << 32) | local)
}

fn local_id(node: u64) -> u64 {
    node & 0xFFFF_FFFF
}

const SCREEN_SPLASH: u8 = 0;
const SCREEN_TITLE: u8 = 1;
const SCREEN_GAME: u8 = 2;

pub const MODE_PLAY: u8 = 0;
pub const MODE_ANALYSIS: u8 = 1;
pub const MODE_EDITOR: u8 = 2;
pub const MODE_PUZZLE: u8 = 3;

pub const PUZZLE_NONE: u8 = 0;
pub const PUZZLE_YOUR_TURN: u8 = 1;
pub const PUZZLE_AWAITING_REPLY: u8 = 2;
pub const PUZZLE_WRONG_MOVE: u8 = 3;
pub const PUZZLE_SOLVED: u8 = 4;
pub const PUZZLE_SOLUTION: u8 = 5;

const PIECE_NAMES: [&str; 7] = ["", "pawn", "knight", "bishop", "rook", "queen", "king"];
const PROMOTION_NAMES: [&str; 4] = ["Queen", "Rook", "Bishop", "Knight"];

/// A command issued by assistive technology. Main applies it to the same
/// input state the keyboard drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Continue past the splash or title screen.
    Dismiss,
    /// Act on a board square, indexed rank 1 first, file a first.
    Square(u8),
    /// Pick one of the four promotion pieces, in [`PROMOTION_ROLES`] order.
    Promote(u8),
    /// Dismiss the promotion picker without playing a move.
    CancelPromotion,
    /// Start a fresh game or restart the current puzzle.
    Restart,
    /// Jump to the start of the move list.
    NavFirst,
    /// Step one ply back.
    NavPrev,
    /// Step one ply forward.
    NavNext,
    /// Jump to the end of the move list.
    NavLast,
    /// Toggle the mode menu.
    Menu,
    /// Select a mode by [`MODE_*`] code.
    SelectMode(u8),
    /// Highlight the puzzle's expected piece.
    PuzzleHint,
    /// Play the rest of the puzzle solution.
    PuzzleSolution,
    /// Load the next built-in puzzle.
    PuzzleNext,
}

/// Everything the accessibility tree needs, as plain comparable data.
///
/// Arrays keep snapshot comparison allocation-free in the frame loop.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// Context generation; bumped on mode or puzzle changes so commands issued
    /// against an earlier accessibility tree cannot act on the new one.
    pub epoch: u64,
    pub screen: u8,
    /// 0 = none, 1 = white, 2 = black.
    pub turn: u8,
    /// Per-square (colour, role) codes; 0,0 means empty.
    pub pieces: [(u8, u8); 64],
    pub selected: Option<u8>,
    pub focus: Option<u8>,
    pub legal: [bool; 64],
    /// Promotion landing square and mover colour.
    pub promotion: Option<(u8, u8)>,
    pub check: bool,
    pub checkmate: bool,
    pub over: bool,
    pub mode: u8,
    pub ply: u16,
    pub ply_count: u16,
    /// One of `PUZZLE_*`; `PUZZLE_NONE` outside Puzzle mode.
    pub puzzle_status: u8,
    /// Temporary puzzle message, e.g. "Try again".
    pub puzzle_message: &'static str,
    /// Name of the active puzzle, empty outside Puzzle mode.
    pub puzzle_title: &'static str,
    /// Screen index of the hinted piece while a puzzle hint is highlighted.
    pub puzzle_hint_square: Option<u8>,
    /// True while the mode menu is open.
    pub menu_open: bool,
    /// True while board piece moves are temporarily paused.
    pub moves_paused: bool,
    /// True while move-list navigation is temporarily paused.
    pub nav_paused: bool,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            epoch: 1,
            screen: 0,
            turn: 0,
            pieces: [(0, 0); 64],
            selected: None,
            focus: None,
            legal: [false; 64],
            promotion: None,
            check: false,
            checkmate: false,
            over: false,
            mode: MODE_PLAY,
            ply: 0,
            ply_count: 1,
            puzzle_status: PUZZLE_NONE,
            puzzle_message: "",
            puzzle_title: "",
            puzzle_hint_square: None,
            menu_open: false,
            moves_paused: false,
            nav_paused: false,
        }
    }
}

impl Snapshot {
    /// A splash or title snapshot; those screens expose one control.
    pub fn first_run(is_splash: bool) -> Self {
        Self {
            screen: if is_splash {
                SCREEN_SPLASH
            } else {
                SCREEN_TITLE
            },
            ..Self::default()
        }
    }

    /// A board snapshot built from the game and input state.
    pub fn board(game: &crate::game::Game, input: &super::input::InputState, mode: u8) -> Self {
        let mut snapshot = Self {
            screen: SCREEN_GAME,
            turn: match game.turn() {
                Color::White => 1,
                Color::Black => 2,
            },
            check: game.is_check(),
            checkmate: game.is_checkmate(),
            over: game.is_game_over(),
            mode,
            ply: game.ply() as u16,
            ply_count: game.ply_count() as u16,
            ..Self::default()
        };
        for index in 0..64u8 {
            let square = square_at(index);
            if let Some(piece) = game.piece_at(square) {
                snapshot.pieces[index as usize] = (color_code(piece.color), role_code(piece.role));
            }
        }
        let view = input.view();
        snapshot.selected = view.selected.map(square_index);
        snapshot.focus = Some(square_index(input.focus_square()));
        if let Some(from) = view.selected {
            for target in game.legal_targets(from) {
                snapshot.legal[square_index(target) as usize] = true;
            }
        }
        snapshot.promotion = view
            .promotion
            .map(|(square, color)| (square_index(square), color_code(color)));
        snapshot
    }
}

/// Owns the platform adapter and the state it publishes.
pub struct ScreenReader {
    adapter: PlatformAdapter,
    shared: Arc<Mutex<Shared>>,
    last: Option<Snapshot>,
}

impl ScreenReader {
    /// Creates the platform adapter. If no native view is available the tree
    /// stays dormant; the rest of the game is unaffected.
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        Self {
            adapter: PlatformAdapter::new(&shared),
            shared,
            last: None,
        }
    }

    /// Publishes `snapshot` if it differs from the last one. Assistive
    /// technology can also ask for the whole tree at any time through the
    /// activation handler, which reads the same shared snapshot.
    pub fn update(&mut self, snapshot: Snapshot) {
        let changed = self.last.as_ref() != Some(&snapshot);
        if changed {
            self.last = Some(snapshot.clone());
            if let Ok(mut shared) = self.shared.lock() {
                shared.snapshot = snapshot.clone();
                shared.epoch = snapshot.epoch;
            }
        }

        // The first canvas frame can run before the window exists or is key.
        // Keep retrying even when nothing changed, otherwise a background
        // launch with no moves would never attach VoiceOver at all.
        #[cfg(target_os = "macos")]
        let attached = match &mut self.adapter {
            PlatformAdapter::Mac(adapter) if adapter.is_none() => {
                let shared = Arc::clone(&self.shared);
                *adapter = macos_adapter(&shared);
                adapter.is_some()
            }
            _ => false,
        };
        #[cfg(not(target_os = "macos"))]
        let attached = false;

        if !changed && !attached {
            return;
        }

        match &mut self.adapter {
            #[cfg(target_os = "linux")]
            PlatformAdapter::Unix(adapter) => adapter.update_if_active(|| build_tree(&snapshot)),
            #[cfg(target_os = "macos")]
            PlatformAdapter::Mac(adapter) => {
                if let Some(adapter) = adapter
                    && let Some(events) = adapter.update_if_active(|| build_tree(&snapshot))
                {
                    events.raise();
                }
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            PlatformAdapter::Dormant => {}
        }
    }

    /// Returns actions queued by assistive technology since the last frame,
    /// dropping any issued against a superseded snapshot.
    pub fn take_commands(&mut self) -> Vec<Command> {
        let epoch = self.last.as_ref().map_or(1, |snapshot| snapshot.epoch);
        match self.shared.lock() {
            Ok(mut shared) => filter_commands(std::mem::take(&mut shared.commands), epoch),
            Err(_) => Vec::new(),
        }
    }
}

/// Drops actions issued against a superseded accessibility tree.
fn filter_commands(commands: Vec<(u64, Command)>, epoch: u64) -> Vec<Command> {
    commands
        .into_iter()
        .filter(|(queued_epoch, _)| *queued_epoch == epoch)
        .map(|(_, command)| command)
        .collect()
}

impl Default for ScreenReader {
    fn default() -> Self {
        Self::new()
    }
}

struct Shared {
    snapshot: Snapshot,
    epoch: u64,
    commands: Vec<(u64, Command)>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            snapshot: Snapshot::default(),
            epoch: 1,
            commands: Vec::new(),
        }
    }
}

enum PlatformAdapter {
    #[cfg(target_os = "linux")]
    Unix(accesskit_unix::Adapter),
    #[cfg(target_os = "macos")]
    Mac(Option<accesskit_macos::SubclassingAdapter>),
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    Dormant,
}

impl PlatformAdapter {
    fn new(shared: &Arc<Mutex<Shared>>) -> Self {
        #[cfg(target_os = "linux")]
        {
            let mut adapter = accesskit_unix::Adapter::new(
                InitialTree {
                    shared: Arc::clone(shared),
                },
                Actions {
                    shared: Arc::clone(shared),
                },
                Deactivate,
            );
            // Mark the single game window as host-focused. AccessKit emits
            // AT-SPI Focused events for tree focus changes regardless of this
            // flag (see AdapterChangeHandler::focus_moved), but the window's
            // Active state, which some screen readers require before they
            // announce those events, is derived from it.
            adapter.update_window_focus_state(true);
            Self::Unix(adapter)
        }
        #[cfg(target_os = "macos")]
        {
            // The first canvas frame may run before the window is key, so
            // `update` retries until a content view can be found.
            Self::Mac(macos_adapter(shared))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = shared;
            Self::Dormant
        }
    }
}

/// Builds the self-installing macOS adapter once a content view exists.
///
/// AccessKit documents that `SubclassingAdapter::new` must run before the
/// view is shown or focused. macroquad/miniquad creates, focuses and orders
/// the canvas front during window setup, before the game coroutine can run,
/// so attachment here is necessarily best-effort. If AppKit has not observed
/// the view, VoiceOver gets the full tree; otherwise the game still runs
/// normally without a screen-reader tree. There is no window-creation hook
/// in macroquad that would allow earlier installation.
#[cfg(target_os = "macos")]
fn macos_adapter(shared: &Arc<Mutex<Shared>>) -> Option<accesskit_macos::SubclassingAdapter> {
    let view = macos_content_view()?;
    // Only SubclassingAdapter installs the NSAccessibility callbacks
    // (children, focus and hit test) and connects the activation handler
    // that supplies the first tree. The plain Adapter would expose no
    // controls to VoiceOver. It retains the view, so the pointer stays valid.
    let mut adapter = unsafe {
        accesskit_macos::SubclassingAdapter::new(
            view,
            InitialTree {
                shared: Arc::clone(shared),
            },
            Actions {
                shared: Arc::clone(shared),
            },
        )
    };
    if let Some(events) = adapter.update_view_focus_state(true) {
        events.raise();
    }
    Some(adapter)
}

/// Supplies a complete tree when a screen reader activates.
struct InitialTree {
    shared: Arc<Mutex<Shared>>,
}

impl ActivationHandler for InitialTree {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let shared = self.shared.lock().ok()?;
        Some(build_tree(&shared.snapshot))
    }
}

struct Actions {
    shared: Arc<Mutex<Shared>>,
}

impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        // Focus is published through `TreeUpdate::focus`, which is driven by
        // game state. Nodes only advertise Click, the one action we handle.
        let accepted = if let Ok(mut shared) = self.shared.lock()
            && let Some((epoch, command)) = command_for_request(&shared, request)
        {
            shared.commands.push((epoch, command));
            true
        } else {
            false
        };
        if accepted {
            // The main loop blocks when idle, so wake it for this action.
            // miniquad's schedule_update sends over a thread-safe channel.
            schedule_update();
        }
    }
}

/// Returns a command only when the click targets the currently published tree.
fn command_for_request(shared: &Shared, request: ActionRequest) -> Option<(u64, Command)> {
    if request.action != Action::Click
        || (request.target_node.0 >> 32) != (shared.epoch & 0xFFFF_FFFF)
    {
        return None;
    }
    Some((shared.epoch, action_to_command(request.target_node.0)?))
}

/// Maps a tree node to the game command it represents. Pure so it can be
/// tested without a window.
fn action_to_command(node: u64) -> Option<Command> {
    let node = local_id(node);
    match node {
        PROMPT => Some(Command::Dismiss),
        RESTART => Some(Command::Restart),
        id if (SQUARE_BASE..SQUARE_BASE + 64).contains(&id) => {
            Some(Command::Square((id - SQUARE_BASE) as u8))
        }
        id if (PROMOTION_BASE..PROMOTION_BASE + 4).contains(&id) => {
            Some(Command::Promote((id - PROMOTION_BASE) as u8))
        }
        PROMOTION_CANCEL => Some(Command::CancelPromotion),
        id if (NAV_BASE..NAV_BASE + 5).contains(&id) => match id - NAV_BASE {
            0 => Some(Command::NavFirst),
            1 => Some(Command::NavPrev),
            2 => Some(Command::NavNext),
            3 => Some(Command::NavLast),
            _ => Some(Command::Menu),
        },
        id if (PUZZLE_BASE..PUZZLE_BASE + 3).contains(&id) => match id - PUZZLE_BASE {
            0 => Some(Command::PuzzleHint),
            1 => Some(Command::PuzzleSolution),
            _ => Some(Command::PuzzleNext),
        },
        id if (MENU_BASE..MENU_BASE + 4).contains(&id) => {
            Some(Command::SelectMode((id - MENU_BASE) as u8))
        }
        _ => None,
    }
}

/// Linux adapters ask to drop cached state when no client is reading.
#[cfg(target_os = "linux")]
struct Deactivate;

#[cfg(target_os = "linux")]
impl DeactivationHandler for Deactivate {
    fn deactivate_accessibility(&mut self) {}
}

/// Builds a complete tree for one snapshot.
fn build_tree(snapshot: &Snapshot) -> TreeUpdate {
    let id = |local: u64| tagged_id(snapshot.epoch, local);
    let mut nodes: Vec<(NodeId, Node)> = Vec::with_capacity(80);
    let mut root = Node::new(Role::Window);
    root.set_label("buriburichess");

    let mut focus = id(ROOT);
    if snapshot.screen == SCREEN_GAME {
        let mut status = Node::new(Role::Status);
        status.set_label(status_text(snapshot));
        root.push_child(id(STATUS));
        nodes.push((id(STATUS), status));

        let mut hint = Node::new(Role::Label);
        hint.set_value(hint_text(snapshot));
        root.push_child(id(HINT));
        nodes.push((id(HINT), hint));

        let mut grid = Node::new(Role::Group);
        grid.set_label("Chess board");
        for rank_index in (0..8u8).rev() {
            for file_index in 0..8u8 {
                let index = rank_index * 8 + file_index;
                let mut square = Node::new(Role::Button);
                square.set_label(square_label(snapshot, index));
                let description = square_description(snapshot, index);
                if !description.is_empty() {
                    square.set_description(description);
                }
                if snapshot.selected == Some(index) {
                    square.set_selected(true);
                }
                // Board clicks are suspended while a promotion is pending or
                // board interaction is temporarily paused (turn/reply/takeback).
                if snapshot.promotion.is_none()
                    && !snapshot.moves_paused
                    && snapshot.mode != MODE_EDITOR
                {
                    square.add_action(Action::Click);
                }
                let square_id = id(SQUARE_BASE + index as u64);
                grid.push_child(square_id);
                nodes.push((square_id, square));
                if snapshot.focus == Some(index) {
                    focus = square_id;
                }
            }
        }
        root.push_child(id(GRID));
        nodes.push((id(GRID), grid));

        if let Some((_to, color)) = snapshot.promotion {
            let mut group = Node::new(Role::Group);
            group.set_label(format!("Promote the {} pawn", color_name(color)));
            for (index, name) in PROMOTION_NAMES.iter().enumerate() {
                let mut choice = Node::new(Role::Button);
                choice.set_label(format!("{name} ({})", index + 1));
                choice.add_action(Action::Click);
                let choice_id = id(PROMOTION_BASE + index as u64);
                group.push_child(choice_id);
                nodes.push((choice_id, choice));
            }
            let mut cancel = Node::new(Role::Button);
            cancel.set_label("Cancel promotion (Esc)");
            cancel.add_action(Action::Click);
            group.push_child(id(PROMOTION_CANCEL));
            nodes.push((id(PROMOTION_CANCEL), cancel));
            root.push_child(id(PROMOTION_GROUP));
            nodes.push((id(PROMOTION_GROUP), group));
            focus = id(PROMOTION_BASE);
        }

        let nav_labels = [
            "First move",
            "Previous move",
            "Next move",
            "Last move",
            "Menu",
        ];
        let nav_enabled = [
            nav_history_enabled(snapshot),
            nav_history_enabled(snapshot),
            nav_history_enabled(snapshot),
            nav_history_enabled(snapshot),
            true,
        ];
        let mut nav_group = Node::new(Role::Group);
        nav_group.set_label("Move list navigation");
        for (index, label) in nav_labels.iter().enumerate() {
            let mut button = Node::new(Role::Button);
            button.set_label(*label);
            if nav_enabled[index] {
                button.add_action(Action::Click);
            }
            let button_id = id(NAV_BASE + index as u64);
            nav_group.push_child(button_id);
            nodes.push((button_id, button));
        }
        root.push_child(id(NAV_GROUP));
        nodes.push((id(NAV_GROUP), nav_group));

        if snapshot.mode == MODE_PUZZLE {
            let puzzle_labels = ["Get a hint", "View the solution", "Next puzzle"];
            let puzzle_enabled = [
                snapshot.puzzle_status == PUZZLE_YOUR_TURN,
                snapshot.puzzle_status != PUZZLE_SOLUTION,
                true,
            ];
            let mut puzzle_group = Node::new(Role::Group);
            puzzle_group.set_label("Puzzle controls");
            for (index, label) in puzzle_labels.iter().enumerate() {
                let mut button = Node::new(Role::Button);
                button.set_label(*label);
                if puzzle_enabled[index] {
                    button.add_action(Action::Click);
                }
                let button_id = id(PUZZLE_BASE + index as u64);
                puzzle_group.push_child(button_id);
                nodes.push((button_id, button));
            }
            root.push_child(id(PUZZLE_GROUP));
            nodes.push((id(PUZZLE_GROUP), puzzle_group));
        }

        if snapshot.menu_open {
            let mut menu_group = Node::new(Role::Group);
            menu_group.set_label("Mode menu");
            for (index, label) in ["Play", "Analysis", "Editor", "Puzzle"].iter().enumerate() {
                let mut choice = Node::new(Role::Button);
                choice.set_label(*label);
                if snapshot.mode == index as u8 {
                    choice.set_selected(true);
                }
                choice.add_action(Action::Click);
                let choice_id = id(MENU_BASE + index as u64);
                menu_group.push_child(choice_id);
                nodes.push((choice_id, choice));
            }
            root.push_child(id(MENU_GROUP));
            nodes.push((id(MENU_GROUP), menu_group));
        }

        let mut restart = Node::new(Role::Button);
        restart.set_label(if snapshot.mode == MODE_PUZZLE {
            "Restart puzzle (R)"
        } else {
            "Restart game (R)"
        });
        restart.add_action(Action::Click);
        root.push_child(id(RESTART));
        nodes.push((id(RESTART), restart));
    } else {
        let mut prompt = Node::new(Role::Button);
        prompt.set_label(if snapshot.screen == SCREEN_SPLASH {
            "buriburichess. Click or press any key to play."
        } else {
            "buriburichess. Click or press any key to start a local two-player game."
        });
        prompt.add_action(Action::Click);
        root.push_child(id(PROMPT));
        nodes.push((id(PROMPT), prompt));
        focus = id(PROMPT);
    }

    nodes.push((id(ROOT), root));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(id(ROOT))),
        tree_id: TreeId::ROOT,
        focus,
    }
}

/// Converts a screen index (rank 1 first, file a first) to a shakmaty square.
pub fn square_at(index: u8) -> Square {
    Square::from_coords(File::new((index % 8) as u32), Rank::new((index / 8) as u32))
}

/// Converts a shakmaty square to a screen index.
pub fn square_index(square: Square) -> u8 {
    square.rank().to_u32() as u8 * 8 + square.file().to_u32() as u8
}

fn color_code(color: Color) -> u8 {
    if color == Color::White { 1 } else { 2 }
}

fn color_name(code: u8) -> &'static str {
    if code == 1 { "white" } else { "black" }
}

fn role_code(role: PieceRole) -> u8 {
    match role {
        PieceRole::Pawn => 1,
        PieceRole::Knight => 2,
        PieceRole::Bishop => 3,
        PieceRole::Rook => 4,
        PieceRole::Queen => 5,
        PieceRole::King => 6,
    }
}

fn square_coordinate(index: u8) -> String {
    let (file, rank) = (index % 8, index / 8 + 1);
    format!("{}{}", (b'a' + file) as char, rank)
}

fn square_label(snapshot: &Snapshot, index: u8) -> String {
    let coordinate = square_coordinate(index);
    let (color, role) = snapshot.pieces[index as usize];
    if role == 0 {
        format!("{coordinate}, empty")
    } else {
        format!(
            "{coordinate}, {} {}",
            color_name(color),
            PIECE_NAMES[role as usize]
        )
    }
}

fn square_description(snapshot: &Snapshot, index: u8) -> String {
    let mut description = String::new();
    if snapshot.legal[index as usize] {
        description.push_str("Legal destination. ");
    }
    if snapshot.selected == Some(index) {
        description.push_str("Selected. ");
    }
    if snapshot.focus == Some(index) {
        description.push_str("Focused. ");
    }
    if snapshot.puzzle_hint_square == Some(index) {
        description.push_str("Hinted move starts here. ");
    }
    description
}

fn mode_name(mode: u8) -> &'static str {
    match mode {
        MODE_ANALYSIS => "Analysis",
        MODE_EDITOR => "Editor",
        MODE_PUZZLE => "Puzzle",
        _ => "Play",
    }
}

/// True while the move-list nav buttons can step history safely.
fn nav_history_enabled(snapshot: &Snapshot) -> bool {
    if snapshot.nav_paused {
        return false;
    }
    match snapshot.mode {
        MODE_EDITOR => false,
        MODE_PUZZLE => matches!(snapshot.puzzle_status, PUZZLE_SOLVED | PUZZLE_SOLUTION),
        _ => true,
    }
}

fn hint_text(snapshot: &Snapshot) -> String {
    let step = if snapshot.mode == MODE_PUZZLE {
        "Use Get a hint, View the solution or Next puzzle."
    } else if snapshot.mode == MODE_EDITOR {
        "C clears the board, S restores the starting position, T switches the side to move, and Enter plays."
    } else if snapshot.mode == MODE_ANALYSIS {
        "Left or Right or comma or period steps moves. Home and End jump."
    } else {
        "Comma or period steps moves. Home and End jump."
    };
    let restart = if snapshot.mode == MODE_PUZZLE {
        "R restarts the puzzle."
    } else {
        "R restarts."
    };
    format!(
        "Click a piece then a square, or drag it. Arrows and Enter also work. {step} Tab changes mode. {restart}"
    )
}

fn status_text(snapshot: &Snapshot) -> String {
    let side = if snapshot.turn == 1 { "White" } else { "Black" };
    let mode = mode_name(snapshot.mode);
    let ply = snapshot.ply;
    let last = snapshot.ply_count.saturating_sub(1);
    let base = if snapshot.mode == MODE_PUZZLE {
        if !snapshot.puzzle_message.is_empty() {
            format!("{}.", snapshot.puzzle_message.trim_end_matches(['!', '.']))
        } else if let Some(index) = snapshot.puzzle_hint_square {
            format!(
                "Hint highlights {}. Find the best move.",
                square_coordinate(index)
            )
        } else {
            match snapshot.puzzle_status {
                PUZZLE_SOLVED => "Puzzle solved.".to_string(),
                PUZZLE_SOLUTION => "Solution shown.".to_string(),
                _ => format!("Find the best move for {}.", side.to_lowercase()),
            }
        }
    } else if snapshot.checkmate {
        let winner = if snapshot.turn == 1 { "Black" } else { "White" };
        format!("Checkmate. {winner} wins. Press R to restart.")
    } else if snapshot.over {
        "Game over. The game is drawn. Press R to restart.".to_string()
    } else if snapshot.check {
        format!("{side} king is in check. {side} to move.")
    } else {
        format!("{side} to move.")
    };
    let title = if snapshot.mode == MODE_PUZZLE && !snapshot.puzzle_title.is_empty() {
        format!("{} ", snapshot.puzzle_title)
    } else {
        String::new()
    };
    format!("{mode} mode. {title}{base} Ply {ply} of {last}.")
}

/// Returns the NSView that hosts the macroquad canvas, for the macOS adapter.
#[cfg(target_os = "macos")]
fn macos_content_view() -> Option<*mut c_void> {
    use objc2::rc::Retained;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    let marker = MainThreadMarker::new()?;
    let application = NSApplication::sharedApplication(marker);
    if let Some(view) = application
        .keyWindow()
        .or_else(|| unsafe { application.mainWindow() })
        .and_then(|window| window.contentView())
    {
        return Some(Retained::as_ptr(&view) as *mut c_void);
    }
    // Another app may own the key window while our canvas is still starting.
    // Any of our windows with a content view is enough to host the adapter.
    let windows = application.windows();
    for index in 0..windows.count() {
        let window = unsafe { windows.objectAtIndex(index) };
        if let Some(view) = window.contentView() {
            return Some(Retained::as_ptr(&view) as *mut c_void);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::ui::input::InputState;

    fn node(tree: &TreeUpdate, local: u64) -> &Node {
        &tree
            .nodes
            .iter()
            .find(|(node_id, _)| local_id(node_id.0) == local)
            .expect("node exists in tree")
            .1
    }

    #[test]
    fn square_index_roundtrips_for_all_64_squares() {
        for index in 0..64u8 {
            assert_eq!(square_index(square_at(index)), index);
        }
        assert_eq!(square_index(Square::E1), 4);
        assert_eq!(square_index(Square::E8), 60);
    }

    #[test]
    fn commands_from_a_superseded_snapshot_are_dropped() {
        let queued = vec![
            (1, Command::Restart),
            (1, Command::PuzzleSolution),
            (2, Command::NavFirst),
        ];
        assert_eq!(filter_commands(queued, 2), vec![Command::NavFirst]);
    }

    #[test]
    fn action_from_a_superseded_tree_is_rejected_at_delivery() {
        let shared = Shared {
            epoch: 2,
            ..Shared::default()
        };
        let request = |node: NodeId| ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: node,
            data: None,
        };
        let old_solution = request(tagged_id(1, PUZZLE_BASE + 1));
        let current_solution = request(tagged_id(2, PUZZLE_BASE + 1));
        assert_eq!(command_for_request(&shared, old_solution), None);
        assert_eq!(
            command_for_request(&shared, current_solution),
            Some((2, Command::PuzzleSolution))
        );
    }

    #[test]
    fn tree_ids_encode_the_snapshot_generation() {
        let mut snapshot = Snapshot::board(&Game::new(), &InputState::new(), MODE_PUZZLE);
        snapshot.puzzle_status = PUZZLE_YOUR_TURN;
        snapshot.epoch = 7;
        let tree = build_tree(&snapshot);
        let expected_root = tagged_id(7, ROOT);
        assert_eq!(tree.tree.as_ref().unwrap().root, expected_root);
        assert_eq!(tree.focus, tagged_id(7, SQUARE_BASE + 4));
        assert!(tree.nodes.iter().all(|(id, _)| id.0 >> 32 == 7));
        assert_eq!(
            action_to_command(tagged_id(7, PUZZLE_BASE + 1).0),
            Some(Command::PuzzleSolution)
        );
        snapshot.epoch = 8;
        let next = build_tree(&snapshot);
        assert_ne!(tree.nodes[0].0, next.nodes[0].0);
        assert_eq!(next.tree.as_ref().unwrap().root, tagged_id(8, ROOT));
    }

    #[test]
    fn tree_nodes_map_to_game_commands() {
        assert_eq!(action_to_command(PROMPT), Some(Command::Dismiss));
        assert_eq!(action_to_command(RESTART), Some(Command::Restart));
        assert_eq!(action_to_command(SQUARE_BASE), Some(Command::Square(0)));
        assert_eq!(
            action_to_command(SQUARE_BASE + 63),
            Some(Command::Square(63))
        );
        assert_eq!(action_to_command(PROMOTION_BASE), Some(Command::Promote(0)));
        assert_eq!(
            action_to_command(PROMOTION_BASE + 3),
            Some(Command::Promote(3))
        );
        assert_eq!(
            action_to_command(PROMOTION_CANCEL),
            Some(Command::CancelPromotion)
        );
        assert_eq!(action_to_command(NAV_BASE), Some(Command::NavFirst));
        assert_eq!(action_to_command(NAV_BASE + 4), Some(Command::Menu));
        assert_eq!(action_to_command(PUZZLE_BASE), Some(Command::PuzzleHint));
        assert_eq!(
            action_to_command(PUZZLE_BASE + 1),
            Some(Command::PuzzleSolution)
        );
        assert_eq!(
            action_to_command(PUZZLE_BASE + 2),
            Some(Command::PuzzleNext)
        );
        assert_eq!(action_to_command(MENU_BASE), Some(Command::SelectMode(0)));
        assert_eq!(
            action_to_command(MENU_BASE + 3),
            Some(Command::SelectMode(3))
        );
        // Non-actionable and out-of-range nodes produce no command.
        assert_eq!(action_to_command(ROOT), None);
        assert_eq!(action_to_command(SQUARE_BASE + 64), None);
        assert_eq!(action_to_command(MENU_BASE + 4), None);
    }

    #[test]
    fn actionable_nodes_advertise_click_only() {
        let splash = build_tree(&Snapshot::first_run(true));
        assert!(node(&splash, PROMPT).supports_action(Action::Click));
        assert!(!node(&splash, PROMPT).supports_action(Action::Focus));

        let board = build_tree(&Snapshot::board(
            &Game::new(),
            &InputState::new(),
            MODE_PLAY,
        ));
        for id in [SQUARE_BASE, RESTART] {
            assert!(node(&board, id).supports_action(Action::Click), "{id}");
            assert!(!node(&board, id).supports_action(Action::Focus), "{id}");
        }

        let mut promotion = Snapshot::board(&Game::new(), &InputState::new(), MODE_PLAY);
        promotion.promotion = Some((square_index(Square::E8), 1));
        let tree = build_tree(&promotion);
        assert!(node(&tree, PROMOTION_BASE).supports_action(Action::Click));
        assert!(!node(&tree, PROMOTION_BASE).supports_action(Action::Focus));
    }

    #[test]
    fn first_run_tree_exposes_one_clickable_prompt() {
        let tree = build_tree(&Snapshot::first_run(true));
        let prompt = node(&tree, PROMPT);
        assert_eq!(prompt.role(), Role::Button);
        assert!(prompt.label().unwrap().contains("buriburichess"));
        assert!(prompt.supports_action(Action::Click));
        assert_eq!(local_id(tree.focus.0), PROMPT);
        assert_eq!(node(&tree, ROOT).children().len(), 1);
    }

    #[test]
    fn board_tree_names_pieces_turn_and_controls() {
        let snapshot = Snapshot::board(&Game::new(), &InputState::new(), MODE_PLAY);

        assert_eq!(snapshot.turn, 1);
        assert_eq!(snapshot.pieces[square_index(Square::E1) as usize], (1, 6));
        assert_eq!(snapshot.pieces[square_index(Square::E2) as usize], (1, 1));
        assert_eq!(snapshot.pieces[square_index(Square::E4) as usize], (0, 0));
        assert_eq!(snapshot.focus, Some(square_index(Square::E1)));
        assert_eq!(snapshot.mode, MODE_PLAY);
        assert_eq!(snapshot.ply, 0);
        assert_eq!(snapshot.ply_count, 1);

        let tree = build_tree(&snapshot);
        let status = node(&tree, STATUS).label().unwrap();
        assert!(status.contains("Play mode"));
        assert!(status.contains("White to move."));
        assert!(status.contains("Ply 0 of 0."));
        let hint = node(&tree, HINT).value().unwrap();
        assert!(hint.contains("Tab changes mode"));
        assert!(hint.contains("Comma or period steps moves"));
        assert_eq!(node(&tree, GRID).children().len(), 64);
        assert_eq!(
            node(&tree, SQUARE_BASE + square_index(Square::E1) as u64).label(),
            Some("e1, white king")
        );
        assert_eq!(
            node(&tree, SQUARE_BASE + square_index(Square::E4) as u64).label(),
            Some("e4, empty")
        );
        assert_eq!(node(&tree, RESTART).label(), Some("Restart game (R)"));
        assert!(
            node(&tree, ROOT)
                .children()
                .iter()
                .any(|child| local_id(child.0) == RESTART)
        );
        assert!(
            !tree
                .nodes
                .iter()
                .any(|(id, _)| local_id(id.0) == PROMOTION_GROUP)
        );
        assert_eq!(local_id(tree.focus.0), SQUARE_BASE + 4);
    }

    #[test]
    fn board_snapshot_changes_after_a_move() {
        let mut game = Game::new();
        let before = Snapshot::board(&game, &InputState::new(), MODE_PLAY);
        game.try_play(Square::E2, Square::E4).expect("legal move");
        let after = Snapshot::board(&game, &InputState::new(), MODE_ANALYSIS);
        assert_ne!(before, after);
        assert_eq!(after.turn, 2);
        assert_eq!(after.mode, MODE_ANALYSIS);
        assert_eq!(after.ply, 1);
        assert_eq!(after.ply_count, 2);
        assert_eq!(after.pieces[square_index(Square::E2) as usize], (0, 0));
        assert_eq!(after.pieces[square_index(Square::E4) as usize], (1, 1));
        let status = status_text(&after);
        assert!(status.contains("Analysis mode"));
        assert!(status.contains("Ply 1 of 1."));
    }

    #[test]
    fn promotion_tree_offers_four_choices_and_takes_focus() {
        let mut snapshot = Snapshot::board(&Game::new(), &InputState::new(), MODE_PLAY);
        snapshot.promotion = Some((square_index(Square::E8), 1));
        let tree = build_tree(&snapshot);
        assert_eq!(node(&tree, PROMOTION_GROUP).children().len(), 5);
        assert_eq!(node(&tree, PROMOTION_BASE).label(), Some("Queen (1)"));
        assert_eq!(node(&tree, PROMOTION_BASE + 3).label(), Some("Knight (4)"));
        assert_eq!(
            node(&tree, PROMOTION_CANCEL).label(),
            Some("Cancel promotion (Esc)")
        );
        assert_eq!(local_id(tree.focus.0), PROMOTION_BASE);
        assert!(
            !node(&tree, SQUARE_BASE + square_index(Square::D8) as u64)
                .supports_action(Action::Click)
        );
        assert!(node(&tree, PROMOTION_CANCEL).supports_action(Action::Click));
    }

    #[test]
    fn status_text_distinguishes_check_checkmate_draw_and_normal() {
        let mut snapshot = Snapshot::first_run(false);
        snapshot.screen = SCREEN_GAME;
        snapshot.turn = 1;
        snapshot.mode = MODE_PLAY;
        snapshot.ply = 0;
        snapshot.ply_count = 1;
        assert_eq!(
            status_text(&snapshot),
            "Play mode. White to move. Ply 0 of 0."
        );
        snapshot.check = true;
        assert_eq!(
            status_text(&snapshot),
            "Play mode. White king is in check. White to move. Ply 0 of 0."
        );
        snapshot.checkmate = true;
        assert_eq!(
            status_text(&snapshot),
            "Play mode. Checkmate. Black wins. Press R to restart. Ply 0 of 0."
        );
        snapshot.check = false;
        snapshot.checkmate = false;
        snapshot.over = true;
        assert_eq!(
            status_text(&snapshot),
            "Play mode. Game over. The game is drawn. Press R to restart. Ply 0 of 0."
        );
        snapshot.over = false;
        snapshot.mode = MODE_ANALYSIS;
        snapshot.ply = 3;
        snapshot.ply_count = 8;
        assert_eq!(
            status_text(&snapshot),
            "Analysis mode. White to move. Ply 3 of 7."
        );
    }

    #[test]
    fn puzzle_tree_exposes_puzzle_and_menu_controls() {
        let mut snapshot = Snapshot::board(&Game::new(), &InputState::new(), MODE_PUZZLE);
        snapshot.puzzle_status = PUZZLE_YOUR_TURN;
        snapshot.puzzle_message = "Try again";
        snapshot.puzzle_hint_square = Some(square_index(Square::D1));
        snapshot.menu_open = true;
        let tree = build_tree(&snapshot);

        assert_eq!(
            node(&tree, STATUS).label(),
            Some("Puzzle mode. Try again. Ply 0 of 0.")
        );
        assert_eq!(node(&tree, RESTART).label(), Some("Restart puzzle (R)"));
        assert_eq!(
            node(&tree, SQUARE_BASE + square_index(Square::D1) as u64).description(),
            Some("Hinted move starts here. ")
        );
        snapshot.puzzle_message = "";
        assert_eq!(
            status_text(&snapshot),
            "Puzzle mode. Hint highlights d1. Find the best move. Ply 0 of 0."
        );
        assert_eq!(node(&tree, NAV_GROUP).children().len(), 5);
        assert_eq!(node(&tree, NAV_BASE).label(), Some("First move"));
        assert!(!node(&tree, NAV_BASE).supports_action(Action::Click));
        assert_eq!(node(&tree, PUZZLE_GROUP).children().len(), 3);
        assert_eq!(node(&tree, PUZZLE_BASE).label(), Some("Get a hint"));
        assert_eq!(
            node(&tree, PUZZLE_BASE + 1).label(),
            Some("View the solution")
        );
        assert_eq!(node(&tree, PUZZLE_BASE + 2).label(), Some("Next puzzle"));
        assert!(node(&tree, PUZZLE_BASE).supports_action(Action::Click));
        assert_eq!(node(&tree, MENU_GROUP).children().len(), 4);
        assert_eq!(node(&tree, MENU_BASE + 3).label(), Some("Puzzle"));
        assert!(node(&tree, MENU_BASE + 3).supports_action(Action::Click));

        snapshot.puzzle_status = PUZZLE_SOLVED;
        let solved = build_tree(&snapshot);
        assert!(node(&solved, NAV_BASE).supports_action(Action::Click));
        assert!(node(&solved, NAV_BASE + 4).supports_action(Action::Click));
    }

    #[test]
    fn paused_board_turn_hides_square_and_nav_actions() {
        let mut snapshot = Snapshot::board(&Game::new(), &InputState::new(), MODE_PLAY);
        snapshot.moves_paused = true;
        snapshot.nav_paused = true;
        let tree = build_tree(&snapshot);
        for id in [SQUARE_BASE, SQUARE_BASE + 63, NAV_BASE, NAV_BASE + 3] {
            assert!(
                !node(&tree, id).supports_action(Action::Click),
                "{id} should not be clickable while paused"
            );
        }
        assert!(node(&tree, NAV_BASE + 4).supports_action(Action::Click)); // Menu stays clickable
        assert!(node(&tree, RESTART).supports_action(Action::Click));
    }

    #[test]
    fn editor_tree_disables_history_nav_and_explains_editor_keys() {
        let snapshot = Snapshot::board(&Game::new(), &InputState::new(), MODE_EDITOR);
        let tree = build_tree(&snapshot);
        for id in NAV_BASE..NAV_BASE + 4 {
            assert!(!node(&tree, id).supports_action(Action::Click), "{id}");
        }
        assert!(node(&tree, NAV_BASE + 4).supports_action(Action::Click));
        let hint = node(&tree, HINT).value().unwrap();
        assert!(hint.contains("C clears the board"));
        assert!(!hint.contains("steps moves"));
    }
}
