//! Rustudio AI Assistant - first mobile-friendly UI prototype.
//! Uses the existing egui, ureq, and serde_json dependencies from Cargo.toml.
//! API keys are held in memory only and are not written to project files.

use std::sync::{mpsc, Arc, Mutex};

#[derive(Clone)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

struct AssistantState {
    open: bool,
    settings_open: bool,
    api_key: String,
    endpoint: String,
    model: String,
    input: String,
    messages: Vec<ChatMessage>,
    busy: bool,
    connected: bool,
    status: String,
    tx: mpsc::Sender<Result<String, String>>,
    rx: mpsc::Receiver<Result<String, String>>,
}

impl AssistantState {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            open: false,
            settings_open: true,
            api_key: String::new(),
            endpoint: "https://api.openai.com/v1/chat/completions".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            input: String::new(),
            messages: vec![ChatMessage {
                role: "assistant",
                content: "Welcome to Rustudio AI! Add your API settings to start chatting. I can help explain Rustudio and write Luau examples.".to_owned(),
            }],
            busy: false,
            connected: false,
            status: "Not connected".to_owned(),
            tx,
            rx,
        }
    }
}

fn send_request(
    endpoint: String,
    api_key: String,
    model: String,
    history: Vec<(String, String)>,
) -> Result<String, String> {
    let messages: Vec<serde_json::Value> = history
        .into_iter()
        .map(|(role, content)| serde_json::json!({"role": role, "content": content}))
        .collect();

    let payload = serde_json::json!({
        "model": model,
        "messages": messages,
        "temperature": 0.3
    });

    let response = ureq::post(&endpoint)
        .header("Authorization", &format!("Bearer {api_key}"))
        .header("Content-Type", "application/json")
        .send_json(payload)
        .map_err(|e| format!("Connection failed: {e}"))?;

    let body: serde_json::Value = response
        .into_body()
        .read_json()
        .map_err(|e| format!("Could not read response: {e}"))?;

    body["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            body["error"]["message"]
                .as_str()
                .unwrap_or("The API response did not contain a chat message.")
                .to_owned()
        })
}

fn start_chat_request(state: &mut AssistantState, ctx: &egui::Context, test: bool) {
    if state.busy {
        return;
    }
    if state.api_key.trim().is_empty() {
        state.status = "Enter an API key in Settings.".to_owned();
        state.settings_open = true;
        return;
    }
    if state.endpoint.trim().is_empty() || state.model.trim().is_empty() {
        state.status = "Endpoint and model are required.".to_owned();
        state.settings_open = true;
        return;
    }

    let mut history: Vec<(String, String)> = state.messages.iter()
        .map(|m| (m.role.to_owned(), m.content.clone()))
        .collect();

    if test {
        history.push(("user".to_owned(), "Reply with: Rustudio AI connected.".to_owned()));
    } else {
        let prompt = state.input.trim().to_owned();
        if prompt.is_empty() {
            return;
        }
        state.messages.push(ChatMessage { role: "user", content: prompt.clone() });
        history.push(("user".to_owned(), prompt));
        state.input.clear();
    }

    state.busy = true;
    state.status = if test { "Testing connection…".to_owned() } else { "Thinking…".to_owned() };

    let endpoint = state.endpoint.trim().to_owned();
    let api_key = state.api_key.clone();
    let model = state.model.trim().to_owned();
    let tx = state.tx.clone();
    let repaint = ctx.clone();

    std::thread::spawn(move || {
        let result = send_request(endpoint, api_key, model, history);
        let _ = tx.send(result);
        repaint.request_repaint();
    });
}

/// Draw this once per normal editor frame, near the end of RustudioApp::frame.
pub fn show(ctx: &egui::Context) {
    let id = egui::Id::new("rustudio_ai_assistant_state");
    let shared = ctx.data_mut(|data| {
        data.get_temp::<Arc<Mutex<AssistantState>>>(id).unwrap_or_else(|| {
            let value = Arc::new(Mutex::new(AssistantState::new()));
            data.insert_temp(id, value.clone());
            value
        })
    });

    let mut state = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    while let Ok(result) = state.rx.try_recv() {
        state.busy = false;
        match result {
            Ok(reply) => {
                state.connected = true;
                state.status = "Connected".to_owned();
                state.messages.push(ChatMessage { role: "assistant", content: reply });
            }
            Err(error) => {
                state.connected = false;
                state.status = error;
            }
        }
    }

    egui::Area::new(egui::Id::new("rustudio_ai_floating_robot"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -18.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let button = egui::Button::new(egui::RichText::new("🤖").size(25.0))
                .fill(egui::Color32::from_rgb(83, 75, 190))
                .corner_radius(egui::CornerRadius::same(26));
            if ui.add_sized([56.0, 56.0], button)
                .on_hover_text("Rustudio AI Assistant")
                .clicked()
            {
                state.open = !state.open;
            }
        });

    if !state.open {
        return;
    }

    let screen = ctx.content_rect();
    let width = (screen.width() * 0.92).clamp(280.0, 460.0);
    let height = (screen.height() * 0.78).clamp(360.0, 680.0);
    let mut is_open = state.open;

    egui::Window::new("🤖  Assistant")
        .id(egui::Id::new("rustudio_ai_assistant_window"))
        .open(&mut is_open)
        .default_size([width, height])
        .min_width(270.0)
        .min_height(300.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Rustudio AI").strong().size(16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⚙").on_hover_text("API settings").clicked() {
                        state.settings_open = !state.settings_open;
                    }
                    let label = if state.connected { "Connected" } else { "Setup required" };
                    ui.label(egui::RichText::new(label).small());
                });
            });
            ui.separator();

            if state.settings_open {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new("Connect an AI provider").strong());
                    ui.label("OpenAI-compatible Chat Completions API");
                    ui.add(egui::TextEdit::singleline(&mut state.endpoint)
                        .hint_text("API endpoint URL"));
                    ui.add(egui::TextEdit::singleline(&mut state.model)
                        .hint_text("Model name"));
                    ui.add(egui::TextEdit::singleline(&mut state.api_key)
                        .password(true)
                        .hint_text("API key"));
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!state.busy, egui::Button::new("Connect & test")).clicked() {
                            start_chat_request(&mut state, ctx, true);
                        }
                        if ui.button("Hide").clicked() {
                            state.settings_open = false;
                        }
                    });
                    ui.label(egui::RichText::new(
                        "The key is kept in memory for this app session only. Never paste it into GitHub or share it."
                    ).weak().small());
                });
                ui.add_space(6.0);
            }

            egui::ScrollArea::vertical()
                .id_salt("rustudio_ai_chat_messages")
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for message in &state.messages {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            let title = if message.role == "user" { "You" } else { "Assistant" };
                            ui.label(egui::RichText::new(title).strong().small());
                            ui.add(egui::Label::new(&message.content).wrap());
                        });
                        ui.add_space(5.0);
                    }
                    if state.busy {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Assistant is thinking…");
                        });
                    }
                });

            ui.separator();
            ui.add(egui::TextEdit::multiline(&mut state.input)
                .desired_rows(2)
                .hint_text("Ask Rustudio AI…"));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&state.status).weak().small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_send = state.connected && !state.busy && !state.input.trim().is_empty();
                    if ui.add_enabled(can_send, egui::Button::new("Send ➤")).clicked() {
                        start_chat_request(&mut state, ctx, false);
                    }
                });
            });
        });

    state.open = is_open;
}
