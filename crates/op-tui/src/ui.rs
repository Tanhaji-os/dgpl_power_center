use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::App;

pub fn render(frame: &mut Frame, app: &App) {
    let size = frame.area();

    // Vertical layout: Header, Metrics Row 1, Metrics Row 2, Controls, Banner
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(3),  // Header
            Constraint::Length(7),  // Row 1: Battery & CPU
            Constraint::Length(7),  // Row 2: Fans & GPU/Display
            Constraint::Length(6),  // Quick Controls
            Constraint::Length(3),  // Feedback Banner / Status
        ])
        .split(size);

    // 1. Header with integrated [ ❌ Exit Dashboard ] button
    let header_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(40), Constraint::Length(26)])
        .split(chunks[0]);

    let header_text = vec![
        Line::from(vec![
            Span::styled("👑 OP POWER TUI", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw(" — "),
            Span::styled("Workstation Thermal, Power & Hardware Cockpit", Style::default().fg(Color::White)),
            Span::raw(" ("),
            Span::styled("v1.4 Native Rust", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw(")"),
        ]),
        Line::from(vec![
            Span::styled("Platform: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                format!(
                    "{} | {} | {}",
                    app.telemetry.hardware.cpu_model,
                    if app.telemetry.hardware.has_dgpu {
                        &app.telemetry.hardware.dgpu_model
                    } else {
                        "Integrated Graphics"
                    },
                    app.telemetry.hardware.os_pretty_name
                ),
                Style::default().fg(Color::Gray),
            ),
        ]),
    ];
    let header = Paragraph::new(header_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Cyan)),
        );
    frame.render_widget(header, header_chunks[0]);

    let exit_button_text = vec![
        Line::from(vec![
            Span::styled(" ❌ QUIT / EXIT [Q] ", Style::default().fg(Color::White).bg(Color::Red).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Press Q, Esc, Ctrl+C", Style::default().fg(Color::LightRed)),
        ]),
    ];
    let exit_btn = Paragraph::new(exit_button_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Red)),
        );
    frame.render_widget(exit_btn, header_chunks[1]);

    // 2. Metrics Row 1 (Battery & CPU)
    let row1_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[1]);

    // 2A: Battery & AC Card
    let bat_pct = app.telemetry.power.battery_percent;
    let bat_color = if bat_pct > 50 {
        Color::Green
    } else if bat_pct > 25 {
        Color::Yellow
    } else {
        Color::Red
    };

    let ac_str = if app.telemetry.power.ac_online {
        if app.telemetry.power.battery_percent >= 98 {
            "⚡ AC Connected (Full)"
        } else {
            "⚡ AC Connected (Charging)"
        }
    } else {
        "🔋 On Battery Power"
    };

    let est_str = app.telemetry.power.est_time_str();
    let energy_str = app.telemetry.power.energy_summary_str();

    let bat_lines = vec![
        Line::from(vec![
            Span::styled("Power Supply : ", Style::default().fg(Color::DarkGray)),
            Span::styled(ac_str, Style::default().fg(if app.telemetry.power.ac_online { Color::Yellow } else { Color::Green }).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Energy Store : ", Style::default().fg(Color::DarkGray)),
            Span::styled(energy_str, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Power Rate   : ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{:.1} W", app.telemetry.power.discharge_watts), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  |  {}", est_str), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        ]),
    ];

    let bat_block = Paragraph::new(bat_lines).block(
        Block::default()
            .title(" 🔋 BATTERY & AC POWER ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(bat_color)),
    );
    frame.render_widget(bat_block, row1_chunks[0]);

    // 2B: CPU Thermals & Scaling Card
    let cpu_temp = app.telemetry.cpu_temp_c;
    let temp_color = if cpu_temp < 55.0 {
        Color::Cyan
    } else if cpu_temp < 75.0 {
        Color::Yellow
    } else {
        Color::Red
    };

    let dial_level_str = app
        .telemetry
        .power
        .level
        .map(|l| format!("Level {} ({})", l, app.telemetry.power.level_name))
        .unwrap_or_else(|| app.telemetry.power.level_name.clone());

    let cpu_lines = vec![
        Line::from(vec![
            Span::styled("CPU Temp     : ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{:.1}°C", cpu_temp), Style::default().fg(temp_color).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  |  Freq: {} MHz", app.telemetry.power.current_freq_mhz), Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("Scaling Max  : ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{} MHz", app.telemetry.power.scaling_max_freq_mhz), Style::default().fg(Color::Gray)),
            Span::styled(format!("  |  EPP: {}", app.telemetry.power.current_epp), Style::default().fg(Color::Cyan)),
        ]),
        Line::from(vec![
            Span::styled("Active Dial  : ", Style::default().fg(Color::DarkGray)),
            Span::styled(dial_level_str, Style::default().fg(Color::LightCyan).add_modifier(Modifier::BOLD)),
        ]),
    ];

    let cpu_block = Paragraph::new(cpu_lines).block(
        Block::default()
            .title(" 🌡️ CPU THERMALS & POWER DIAL ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(temp_color)),
    );
    frame.render_widget(cpu_block, row1_chunks[1]);

    // 3. Metrics Row 2 (Fans & GPU/Display)
    let row2_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    // 3A: Dual Active Fans Card
    let fan_status = app.telemetry.fan.clone();
    let (fan_cpu_rpm, fan_gpu_rpm, fan_mode, fan_prof, fan_pwm) = if let Some(ref f) = fan_status {
        (
            f.cpu_rpm,
            f.gpu_rpm,
            f.mode.clone(),
            f.platform_profile.clone(),
            format!("pwm1={}, pwm2={}", f.pwm1, f.pwm2),
        )
    } else {
        (0, 0, "Unknown".to_string(), "balanced".to_string(), "N/A".to_string())
    };

    let fan_color = if fan_mode.contains("Auto") {
        Color::Cyan
    } else if fan_mode.contains("Max") || fan_mode.contains("Turbo") {
        Color::Red
    } else {
        Color::Green
    };

    let fan_lines = vec![
        Line::from(vec![
            Span::styled("CPU Fan Speed: ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{} RPM", fan_cpu_rpm), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled("  |  GPU Fan: ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{} RPM", fan_gpu_rpm), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Control Mode : ", Style::default().fg(Color::DarkGray)),
            Span::styled(fan_mode, Style::default().fg(fan_color).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  |  {}", fan_pwm), Style::default().fg(Color::Gray)),
        ]),
        Line::from(vec![
            Span::styled("ACPI Profile : ", Style::default().fg(Color::DarkGray)),
            Span::styled(fan_prof, Style::default().fg(Color::LightBlue)),
        ]),
    ];

    let fan_count = app.telemetry.hardware.fan_count;
    let fan_title = if fan_count > 0 {
        format!(" 🌪️ {} ACTIVE FANS ", fan_count)
    } else {
        " 🌪️ COOLING SYSTEM ".to_string()
    };

    let fan_block = Paragraph::new(fan_lines).block(
        Block::default()
            .title(fan_title)
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(fan_color)),
    );
    frame.render_widget(fan_block, row2_chunks[0]);

    // 3B: GPU & Display Card
    let is_d3 = app.telemetry.gpu.is_d3cold;
    let gpu_color = if is_d3 { Color::Green } else { Color::Magenta };
    let gpu_state_str = if is_d3 {
        "💤 D3cold 0.0W (Deep Sleep)"
    } else {
        "⚡ D0 Active (~4.1W idle)"
    };

    let hz_str = &app.telemetry.display_hz;
    let hz_color = if hz_str == "40" { Color::Green } else { Color::Blue };

    let gpu_name_label = if app.telemetry.hardware.has_dgpu {
        format!("{}: ", app.telemetry.hardware.dgpu_model)
    } else {
        "GPU: ".to_string()
    };

    let gpu_lines = vec![
        Line::from(vec![
            Span::styled(gpu_name_label, Style::default().fg(Color::DarkGray)),
            Span::styled(gpu_state_str, Style::default().fg(gpu_color).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("Active Apps    : ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{} active", app.telemetry.gpu.active_processes.len()), Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("Display Refresh: ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{} Hz", hz_str), Style::default().fg(hz_color).add_modifier(Modifier::BOLD)),
            Span::styled(if hz_str == "40" { " (Battery Saver Panel Mode)" } else { " (Smooth 60 FPS Mode)" }, Style::default().fg(Color::Gray)),
        ]),
    ];

    let gpu_block = Paragraph::new(gpu_lines).block(
        Block::default()
            .title(" 🎮 DISCRETE GPU & DISPLAY ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(gpu_color)),
    );
    frame.render_widget(gpu_block, row2_chunks[1]);

    // 4. Interactive Quick Controls
    let controls_text = vec![
        Line::from(vec![
            Span::styled("[1-9, 0] ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::raw("Set Power Dial 1-10    "),
            Span::styled("[U] ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw("Ultra-Saving (<2.5W)    "),
            Span::styled("[A] ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw("Auto Intelligent Profile"),
        ]),
        Line::from(vec![
            Span::styled("[F] ", Style::default().fg(Color::LightMagenta).add_modifier(Modifier::BOLD)),
            Span::raw("Cycle Fan (Auto/Max/0) "),
            Span::styled("[R] ", Style::default().fg(Color::Blue).add_modifier(Modifier::BOLD)),
            Span::raw("Cycle Refresh (40/60)   "),
            Span::styled("[G] ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw("Clean GPU to D3cold (0W)"),
        ]),
        Line::from(vec![
            Span::styled("[Q / Esc / Ctrl+C / Click] ", Style::default().fg(Color::White).bg(Color::Red).add_modifier(Modifier::BOLD)),
            Span::styled(" EXIT TUI DASHBOARD CLEANLY BACK TO SHELL", Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD)),
        ]),
    ];

    let controls = Paragraph::new(controls_text).block(
        Block::default()
            .title(" ⌨️ QUICK INTERACTIVE CONTROLS ")
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::Yellow)),
    );
    frame.render_widget(controls, chunks[3]);

    // 5. Feedback Banner / Status Line
    let banner_content = if let Some(ref msg) = app.banner_message {
        Line::from(vec![
            Span::styled("🔔 ", Style::default().fg(Color::Yellow)),
            Span::styled(msg, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
        ])
    } else {
        Line::from(vec![
            Span::styled("● ", Style::default().fg(Color::Green)),
            Span::styled("Live telemetry streaming every 500ms. Press any control key above.", Style::default().fg(Color::DarkGray)),
        ])
    };

    let banner = Paragraph::new(vec![banner_content]).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(banner, chunks[4]);
}
