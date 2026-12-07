use crate::app::sync::SyncChanges;
use crate::core::{GraphAction, Result};
use petgraph::graph::NodeIndex;
// See `history.rs`: crossterm is reached through ratatui so there can only be one of it.
use ratatui::crossterm::event::{self, Event, KeyCode};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame, Terminal,
};
use std::collections::HashSet;
use std::io;

/// An interactive TUI for previewing and filtering the execution DAG. It can skip a task;
/// it cannot change which manager supplies a package: that is `shall teleport`, which writes
/// the move into the file so the next sync agrees with it (#255).
pub struct TuiPreview<'a> {
    pub changes: &'a SyncChanges,
    /// Indices of nodes that the user has opted to skip.
    pub disabled_nodes: HashSet<NodeIndex>,
    pub ui_index_to_node: Vec<NodeIndex>,
    list_state: ListState,
}

impl<'a> TuiPreview<'a> {
    pub fn new(changes: &'a SyncChanges) -> Self {
        let mut list_state = ListState::default();
        if changes.graph.node_count() > 0 {
            list_state.select(Some(0));
        }

        // NodeIndex is not the list position: the graph is sparse, so the UI keeps its own
        // dense index and must map back through this table before touching the graph.
        let ui_index_to_node: Vec<NodeIndex> = changes.graph.node_indices().collect();

        Self {
            changes,
            disabled_nodes: HashSet::new(),
            ui_index_to_node,
            list_state,
        }
    }

    fn get_selected_node(&self) -> Option<NodeIndex> {
        self.list_state
            .selected()
            .and_then(|i| self.ui_index_to_node.get(i).copied())
    }

    /// Returns true if the user confirmed the transaction.
    pub fn run(&mut self) -> Result<bool> {
        // Guard-restored on any exit — see `RawScreenGuard`.
        let _screen = super::RawScreenGuard::enter()?;
        let stdout = io::stdout();
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;

        let result = self.main_loop(&mut terminal);

        terminal.show_cursor()?;
        drop(_screen);
        result
    }

    fn main_loop(&mut self, terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<bool> {
        loop {
            terminal.draw(|f| self.ui(f))?;

            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(false),
                    KeyCode::Enter | KeyCode::Char('y') => return Ok(true),
                    KeyCode::Up | KeyCode::Char('k') => self.previous(),
                    KeyCode::Down | KeyCode::Char('j') => self.next(),
                    KeyCode::Char(' ') => self.toggle_selected(),
                    _ => {}
                }
            }
        }
    }

    fn ui(&mut self, f: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .margin(1)
            .constraints(
                [
                    Constraint::Length(3),
                    Constraint::Min(10),
                    Constraint::Length(4),
                ]
                .as_ref(),
            )
            .split(f.area());

        let header = Paragraph::new("Shall Transaction Preview - Confirm System Changes")
            .block(Block::default().borders(Borders::ALL).title("Status"));
        f.render_widget(header, chunks[0]);

        let items: Vec<ListItem> = self
            .ui_index_to_node
            .iter()
            .map(|&node_idx| {
                let action = &self.changes.graph[node_idx];
                let is_disabled = self.disabled_nodes.contains(&node_idx);

                let (indicator, text, style) = match action {
                    GraphAction::Install(spec) => {
                        let base_style = if is_disabled {
                            Style::default().fg(Color::DarkGray)
                        } else {
                            Style::default().fg(Color::Green)
                        };
                        (
                            "[+]",
                            format!("Install {}:{}", spec.backend, spec.name),
                            base_style,
                        )
                    }
                    GraphAction::Remove { name, backend } => {
                        let base_style = if is_disabled {
                            Style::default().fg(Color::DarkGray)
                        } else {
                            Style::default().fg(Color::Red)
                        };
                        ("[-]", format!("Remove {}:{}", backend, name), base_style)
                    }
                };

                let checkbox = if is_disabled { "[ ]" } else { "[x]" };
                ListItem::new(format!("{} {} {}", checkbox, indicator, text)).style(style)
            })
            .collect();

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("Execution Graph"),
            )
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(40, 40, 40))
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol(">> ");

        f.render_stateful_widget(list, chunks[1], &mut self.list_state);

        let footer = Paragraph::new(
            " [SPACE] Toggle Task \n [ENTER/Y] Commit Transaction | [ESC/Q] Cancel ",
        )
        .block(Block::default().borders(Borders::ALL).title("Controls"));
        f.render_widget(footer, chunks[2]);
    }

    fn next(&mut self) {
        let total = self.ui_index_to_node.len();
        if total == 0 {
            self.list_state.select(None);
            return;
        }

        let i = match self.list_state.selected() {
            Some(i) if i < total - 1 => i + 1,
            Some(_) | None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        let total = self.ui_index_to_node.len();
        if total == 0 {
            self.list_state.select(None);
            return;
        }

        let i = match self.list_state.selected() {
            Some(0) | None => total - 1,
            Some(i) => i - 1,
        };
        self.list_state.select(Some(i));
    }

    fn toggle_selected(&mut self) {
        if let Some(node_idx) = self.get_selected_node() {
            if self.disabled_nodes.contains(&node_idx) {
                self.disabled_nodes.remove(&node_idx);
            } else {
                self.disabled_nodes.insert(node_idx);
            }
        }
    }

    pub fn get_filtered_changes(&self) -> SyncChanges {
        let mut filtered = self.changes.clone();
        for idx in &self.disabled_nodes {
            filtered.graph.remove_node(*idx);
        }
        filtered
    }
}
