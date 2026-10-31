pub mod app;
pub mod ui;

use app::App;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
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
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        default_hook(info);
    }));

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new();
    let tick_rate = Duration::from_millis(500);
    let mut last_tick = Instant::now();

    let res = run_loop(&mut terminal, &mut app, tick_rate, &mut last_tick);

    // Clean restore
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

fn run_loop<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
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
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => {
                            app.running = false;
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
        }

        if last_tick.elapsed() >= tick_rate {
            app.refresh_telemetry();
            app.check_banner_expiry();
            *last_tick = Instant::now();
        }
    }
    Ok(())
}

