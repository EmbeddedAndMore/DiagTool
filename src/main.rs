use std::time::{Duration, Instant, SystemTime};
use rand::Rng;
use std::sync::mpsc::{ Receiver, Sender, channel};
use std::{io, thread::{self, sleep}};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::{DefaultTerminal, Frame, Terminal,
              prelude::{Buffer, Rect},
              widgets::{Block, Gauge, Widget, Chart},
              layout::{Constraint, Layout},
              text:: {Line, Span, Text},
              style::{
                  palette::tailwind::{BLUE, SKY, SLATE, STONE},
                  Color, Style, Stylize,
              },
};
use ratatui::layout::Alignment;
use ratatui::symbols::Marker;
use ratatui::text::{ToLine, ToText};

const  APP_NAME: &str = "Sherlok";

use ratatui::widgets::{Axis, Borders, Dataset, GraphType};

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();

    // Create the channel via which the events will be sent to the main app.
    let (event_tx, event_rx) = channel::<Event>();

    // Thread to listen for input events.
    let tx_to_input_events = event_tx.clone();
    thread::spawn(move || {
        handle_input_events(tx_to_input_events);
    });

    // Thread for liveliness
    let tx_to_liveliness = event_tx.clone();
    thread::spawn(move || {
        check_liveliness(tx_to_liveliness);
    });


    let tx_to_plc_liveliness = event_tx.clone();
    thread::spawn(move || {
        check_plc_liveliness(tx_to_plc_liveliness);
    });

    let mut app = App {
        exit: false,
        liveliness_hist: vec![(0.0,0.0),(1.0,1.0),(2.0,1.0),(3.0,1.0),(4.0,1.0)],
        liveliness_status: "offline".to_string(),
        mqtt_mgs_per_sec: vec![],
        plc_liveliness_hist: vec![],
        plc_liveliness_status: "offline".to_string(),
        plc_received_topic: vec![],
        active_wan_interface_hist: vec![],
        active_wan_interface_status: "UnKnown".to_string(),
    };

    let result = app.run(&mut terminal, event_rx);
    ratatui::restore();
    result
}

enum EventType{
    Liveliness,
    Mqtt,
    PLCLiveliness,
    PLCTopics,
    ActiveWAN
}

enum Event {
    KeyboardInput(KeyEvent),
    Liveliness((f64, f64)),
    MqttTopicsPerSecond((f64, f64)),
    PLCLiveliness((f64, f64)),
    PLCReceivedTopics(Vec<Vec<String>>),
    ActiveWANInterface(String)
}

fn handle_input_events(tx: Sender<Event>) {
    loop {
        match crossterm::event::read(){
            Ok(event) => {
                match event{
                    crossterm::event::Event::Key(key) => tx.send(Event::KeyboardInput(key)).unwrap(),
                    _ => {}
                }
            },
            Err(e) => {
                println!("Error: {}", e);
            }
        }
    }
}

fn ping(ip: String) -> bool{
    let addr = ip.parse().unwrap();
    let timeout = Duration::from_secs(1);
    let data = [1, 2, 3, 4]; // Dummy payload

    // Optional settings like TTL
    let options = ping_rs::PingOptions {
        ttl: 128,
        dont_fragment: true
    };
    match ping_rs::send_ping(&addr, timeout, &data, Some(&options)) {
        Ok(reply) => {
            println!(
                "Reply from {}: bytes={} time={}ms",
                reply.address,
                data.len(),
                reply.rtt
            );
            true
        }
        Err(e) => {println!("Ping failed: {:?}", e); false}
    }
}

fn check_liveliness(tx: Sender<Event>) {
    loop {
        let ping_result = ping("8.8.8.8".to_string());
        tx.send(Event::Liveliness((now_epoch(), (ping_result as i32) as f64))).unwrap(); //ToDo: fix unwrap
        sleep(Duration::from_millis(1000));
    }
}

fn check_plc_liveliness(tx: Sender<Event>) {
    loop {
        let ping_result = ping("10.66.83.1".to_string());
        tx.send(Event::PLCLiveliness((now_epoch(), (ping_result as i32) as f64))).unwrap(); //ToDo: fix unwrap
        sleep(Duration::from_millis(1000));
    }
}

struct App{
    exit: bool,

    /// Ping 1.1.1.1 every 5 seconds
    liveliness_hist: Vec<(f64, f64)>,
    /// Just a string representation of last status
    liveliness_status: String,

    /// how many messages with topic 'data' is publishing
    mqtt_mgs_per_sec: Vec<(f64, f64)>,

    /// Ping the PLC every 5 second and check if it is alive
    plc_liveliness_hist: Vec<(f64, f64)>,
    /// Just a string representation of last status
    plc_liveliness_status: String,

    plc_received_topic: Vec<Vec<String>>,

    active_wan_interface_hist: Vec<String>,
    active_wan_interface_status: String
}

impl App {
    const APP_NAME: &str = "Sherlok";

    fn run(&mut self, terminal: &mut DefaultTerminal, rx: Receiver<Event>) -> io::Result<()> {
        while !self.exit {
            let received_event = rx.recv().expect("Sender threads all exited");
            match received_event {
                Event::KeyboardInput(event) => self.handle_keyboard_input(event),
                Event::Liveliness(val) => self.set_liveliness(val),
                Event::MqttTopicsPerSecond(val) => self.set_mqtt_topics_per_second(val),
                Event::PLCLiveliness(val) => self.set_plc_liveliness(val),
                Event::PLCReceivedTopics(val) => self.set_plc_received_topics(val),
                Event::ActiveWANInterface(val) => self.set_active_wan_interface(val)
            }
            terminal.draw(|frame| {self.draw(frame)})?;
        }
        Ok(())
    }
    fn draw(&self, frame: &mut Frame) {
        frame.render_widget(self, frame.area())
    }


    fn handle_keyboard_input(&mut self, e: KeyEvent) {
        if e.kind == KeyEventKind::Press && e.code == KeyCode::Char('q'){
            self.exit = true;
        }
    }

    fn set_liveliness(&mut self, val: (f64, f64)) {
        self.liveliness_hist.push(val);
        self.liveliness_status = val.1.to_string();
    }
    fn set_mqtt_topics_per_second(&mut self, val: (f64, f64)) {
        self.mqtt_mgs_per_sec.push(val);
    }
    fn set_plc_liveliness(&mut self, val: (f64, f64)) {
        self.plc_liveliness_hist.push(val);
        self.plc_liveliness_status = val.1.to_string();
    }
    fn set_plc_received_topics(&mut self, val: Vec<Vec<String>>)  {
        self.plc_received_topic = val;
    }

    fn set_active_wan_interface(&mut self, val: String) {
        self.active_wan_interface_status = val;
    }
}

fn now_epoch()->f64{
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64()
}

fn calculate_x_bound() -> [f64; 2] {
    let start = (SystemTime::now() - Duration::from_secs(60 * 2))
        .duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64();
    let end = now_epoch();
    [start, end]
}


fn create_liveliness_chart(){

}

impl Widget for &App{

    fn render(self, area: Rect, buf: &mut Buffer) {
        let vertical_layout = Layout::vertical(
            [Constraint::Percentage(5),
                Constraint::Percentage(18),
                Constraint::Percentage(18),
                Constraint::Percentage(18),
                Constraint::Percentage(18),
                Constraint::Percentage(18),
                Constraint::Percentage(5)]
        );
        let [header_area, liveliness_area, mqtt_msg_count_area,
        plc_liveliness_area, plc_received_topics_area,
        active_wan_interface_area, footer_area] = vertical_layout.areas(area);

        APP_NAME.bold().fg(SLATE.c200).into_centered_line().render(header_area, buf);

        let liveliness_datasets = vec![
            Dataset::default()
                .name("Internet Connection")
                .marker(Marker::Braille)
                .style(Style::default().fg(Color::Cyan))
                .graph_type(GraphType::Scatter)
                .data(&self.liveliness_hist)
        ];
        let liveliness_chart = Chart::new(liveliness_datasets)
            .block(Block::bordered())
            .x_axis(
                Axis::default()
                    .title("")
                    .style(Style::default().fg(Color::Gray))
                    .labels(["-120s", "now"])
                    .bounds(calculate_x_bound())
            )
            .y_axis(
                Axis::default()
                    .title("")
                    .style(Style::default().fg(Color::Gray))
                    .labels(["0", "1"])
                    .bounds([0.0,1.0])
            );
        let liveliness_block = Block::new()
            .borders(Borders::all())
            .title(" Internet Connection ")
            .title_alignment(Alignment::Center);
        liveliness_chart.block(liveliness_block).render(liveliness_area, buf);

        //===================================================
        let plc_liveliness_datasets = vec![
            Dataset::default()
                .name("Internet Connection")
                .marker(Marker::Braille)
                .style(Style::default().fg(Color::Cyan))
                .graph_type(GraphType::Scatter)
                .data(&self.plc_liveliness_hist)
        ];
        let plc_liveliness_chart = Chart::new(plc_liveliness_datasets)
            .block(Block::bordered())
            .x_axis(
                Axis::default()
                    .title("")
                    .style(Style::default().fg(Color::Gray))
                    .labels(["-120s", "now"])
                    .bounds(calculate_x_bound())
            )
            .y_axis(
                Axis::default()
                    .title("")
                    .style(Style::default().fg(Color::Gray))
                    .labels(["0", "1"])
                    .bounds([0.0, 1.0])
            );
        let plc_liveliness_block = Block::new()
            .borders(Borders::all())
            .title(" PLC Connection ")
            .title_alignment(Alignment::Center);
        plc_liveliness_chart.block(plc_liveliness_block).render(plc_liveliness_area, buf);



    }

}