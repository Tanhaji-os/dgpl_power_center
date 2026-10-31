pub mod app;
pub mod ui;

use app::App;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind,
        KeyModifiers, MouseButton, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{
    io,
    time::{Duration, Instant},
};

pub fn run_dashboard() -> Result<(), Box<dyn std::error::Error>> {
    // Panic hook to guarantee terminal restoration
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        default_hook(info);
    }));

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new();
    let tick_rate = Duration::from_millis(1000);
    let mut last_tick = Instant::now();

    let res = run_loop(&mut terminal, &mut app, tick_rate, &mut last_tick);

    // Clean restore
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    terminal.show_cursor()?;

    res
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    app: &mut App,
    tick_rate: Duration,
    last_tick: &mut Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    while app.running {
        terminal.draw(|f| ui::render(f, app))?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));

        if crossterm::event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind == KeyEventKind::Press {
                        // 1. Comprehensive Control Combinations for Exit (Ctrl+C, Ctrl+Q, Ctrl+D, Ctrl+X)
                        if key.modifiers.contains(KeyModifiers::CONTROL) {
                            match key.code {
                                KeyCode::Char('c') | KeyCode::Char('C')
                                | KeyCode::Char('q') | KeyCode::Char('Q')
                                | KeyCode::Char('x') | KeyCode::Char('X')
                                | KeyCode::Char('d') | KeyCode::Char('D') => {
                                    app.running = false;
                                    break;
                                }
                                _ => {}
                            }
                        }

                        // 2. Direct Single-Key Exit Options (Q, Esc, X)
                        match key.code {
                            KeyCode::Char('q')
                            | KeyCode::Char('Q')
                            | KeyCode::Char('x')
                            | KeyCode::Char('X')
                            | KeyCode::Esc => {
                                app.running = false;
                                break;
                            }
                            KeyCode::Char('1') => app.on_dial(1),
                            KeyCode::Char('2') => app.on_dial(2),
                            KeyCode::Char('3') => app.on_dial(3),
                            KeyCode::Char('4') => app.on_dial(4),
                            KeyCode::Char('5') => app.on_dial(5),
                            KeyCode::Char('6') => app.on_dial(6),
                            KeyCode::Char('7') => app.on_dial(7),
                            KeyCode::Char('8') => app.on_dial(8),
                            KeyCode::Char('9') => app.on_dial(9),
                            KeyCode::Char('0') => app.on_dial(10),
                            KeyCode::Char('u') | KeyCode::Char('U') => app.on_ultra(),
                            KeyCode::Char('a') | KeyCode::Char('A') => app.on_auto(),
                            KeyCode::Char('f') | KeyCode::Char('F') => app.on_fan_cycle(),
                            KeyCode::Char('r') | KeyCode::Char('R') => app.on_refresh_cycle(),
                            KeyCode::Char('g') | KeyCode::Char('G') => app.on_gpu_clean(),
                            _ => {}
                        }
                    }
                }
                Event::Mouse(mouse_event) => {
                    if let MouseEventKind::Down(MouseButton::Left) = mouse_event.kind {
                        // Click on Header Exit button (top right: row 1-3, right 25 cols)
                        // or click on Quick Controls exit row (bottom 5 rows)
                        let (term_w, term_h) = crossterm::terminal::size().unwrap_or((80, 24));
                        if mouse_event.row <= 3 && mouse_event.column >= term_w.saturating_sub(25) {
                            app.running = false;
                            break;
                        }
                        if mouse_event.row >= term_h.saturating_sub(5) {
                            app.running = false;
                            break;
                        }
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }

        if last_tick.elapsed() >= tick_rate {
            app.refresh_telemetry();
            app.check_banner_expiry();
            *last_tick = Instant::now();
        }
    }
    Ok(())
}
