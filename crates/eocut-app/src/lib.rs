use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use eocut_core::{decode_image, interpret_prompt, render_decoded_image_frame, DecodedImage, EffectKind, MediaKind, Project, PromptAction};
use slint::{Timer, TimerMode};

slint::include_modules!();

#[derive(Debug, Clone)]
struct AppState {
    project: Project,
    status: String,
    recent_files: Vec<String>,
    preview_cache: HashMap<String, Arc<DecodedImage>>,
    playhead_ms: u64,
    is_playing: bool,
    preview_dirty: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            project: Project::new("Meu primeiro vídeo"),
            status: "Importe vídeos, fotos ou áudio para começar.".into(),
            recent_files: Vec::new(),
            preview_cache: HashMap::new(),
            playhead_ms: 0,
            is_playing: false,
            preview_dirty: true,
        }
    }
}

static APP_STATE: OnceLock<Arc<Mutex<AppState>>> = OnceLock::new();

fn app_state() -> Arc<Mutex<AppState>> {
    APP_STATE
        .get_or_init(|| Arc::new(Mutex::new(AppState::default())))
        .clone()
}

#[cfg(target_os = "android")]
static ANDROID_APP: OnceLock<slint::android::AndroidApp> = OnceLock::new();

#[cfg(target_os = "android")]
use jni::{
    objects::{JClass, JObject, JString},
    JNIEnv, JavaVM,
};

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    if let Err(error) = slint::android::init(app.clone()) {
        eprintln!("Falha ao inicializar o backend Android do Slint: {error:?}");
        return;
    }
    let _ = ANDROID_APP.set(app);
    run_ui();
}

#[cfg(not(target_os = "android"))]
pub fn run_desktop() {
    run_ui();
}

fn run_ui() {
    let window = match MainWindow::new() {
        Ok(window) => window,
        Err(error) => {
            eprintln!("Não foi possível criar a janela do EoCut: {error:?}");
            return;
        }
    };

    let state = app_state();
    let weak_window = window.as_weak();

    window.on_import_media(move || {
        #[cfg(target_os = "android")]
        request_android_media_picker();

        #[cfg(not(target_os = "android"))]
        {
            let mut state = app_state().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            state.status = "A importação pela galeria está disponível na versão Android.".into();
        }
    });

    {
        let state = state.clone();
        window.on_save_project(move || {
            let project = {
                let state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                state.project.clone()
            };
            let result = save_project(&project);
            let message = match result {
                Ok(path) => format!("Projeto salvo: {}", path.display()),
                Err(error) => format!("Não foi possível salvar: {error}"),
            };
            if let Ok(mut state) = app_state().lock() {
                state.status = message;
            }
        });
    }

    {
        let state = state.clone();
        window.on_new_project(move || {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            state.project = Project::new("Novo projeto");
            state.recent_files.clear();
            state.preview_cache.clear();
            state.playhead_ms = 0;
            state.is_playing = false;
            state.preview_dirty = true;
            state.status = "Novo projeto criado.".into();
        });
    }

    {
        let state = state.clone();
        window.on_apply_effect(move |label| {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match EffectKind::from_label(label.as_str()) {
                Some(effect) => match state.project.add_effect_to_last_clip(effect, 0.5) {
                    Ok(()) => { state.preview_dirty = true; state.status = format!("Efeito {label} adicionado ao último clipe."); },
                    Err(error) => state.status = error.to_string(),
                },
                None => state.status = "Efeito não reconhecido.".into(),
            }
        });
    }

    {
        let state = state.clone();
        window.on_add_animation(move |label| {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match state.project.add_animation_preset(label.as_str()) {
                Ok(()) => { state.preview_dirty = true; state.status = format!("Animação {label} adicionada ao último clipe."); },
                Err(error) => state.status = error.to_string(),
            }
        });
    }

    {
        let state = state.clone();
        window.on_split_last_clip(move || {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match state.project.split_last_clip() {
                Ok(()) => { state.preview_dirty = true; state.status = "Último clipe dividido ao meio.".into(); },
                Err(error) => state.status = error.to_string(),
            }
        });
    }

    {
        let weak = weak_window.clone();
        window.on_select_panel(move |panel| {
            if let Some(window) = weak.upgrade() {
                window.set_active_panel(panel.clone());
            }
            if let Ok(mut state) = app_state().lock() {
                state.status = match panel.as_str() {
                    "Texto" => "Painel Texto selecionado; títulos ainda estão em desenvolvimento.".into(),
                    "Áudio" => "Painel Áudio selecionado; mixagem e formas de onda ainda estão em desenvolvimento.".into(),
                    "Efeitos" => "Escolha um efeito para adicioná-lo ao último clipe.".into(),
                    "Animação" => "Escolha uma animação para adicionar keyframes ao último clipe.".into(),
                    _ => "Adicione vídeos, fotos ou áudio ao projeto.".into(),
                };
            }
        });
    }

    let ai_window = weak_window.clone();
    window.on_apply_prompt(move |prompt| {
        let prompt_text = prompt.to_string();
        let Some(window) = ai_window.upgrade() else {
            return;
        };
        let endpoint = window.get_ai_endpoint().to_string().trim().to_string();
        let access_token = window.get_ai_access_token().to_string();

        if !endpoint.is_empty() {
            if !endpoint.starts_with("https://") {
                if let Ok(mut state) = app_state().lock() {
                    state.status = "Por segurança, o servidor EO AI precisa usar HTTPS.".into();
                }
                return;
            }

            let project_context = {
                let mut state = app_state().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                state.status = "EO AI está analisando o projeto e preparando as edições...".into();
                serde_json::json!({
                    "name": state.project.name,
                    "width": state.project.width,
                    "height": state.project.height,
                    "frame_rate": state.project.frame_rate(),
                    "tracks": state.project.tracks.iter().map(|track| serde_json::json!({
                        "name": track.name,
                        "clips": track.clips.iter().take(40).map(|clip| serde_json::json!({
                            "id": clip.id.get(),
                            "title": clip.title,
                            "kind": format!("{:?}", clip.kind),
                            "start_ms": clip.timeline_start_ms,
                            "source_start_ms": clip.source_start_ms,
                            "duration_ms": clip.duration_ms,
                            "effects": clip.effects.iter().map(|effect| format!("{:?}", effect.kind)).collect::<Vec<_>>(),
                            "animation_count": clip.animations.len()
                        })).collect::<Vec<_>>()
                    })).collect::<Vec<_>>()
                })
            };

            std::thread::spawn(move || {
                let request_body = serde_json::json!({
                    "prompt": prompt_text,
                    "project": project_context
                });
                let response = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(90))
                    .build()
                    .map_err(|error| error.to_string())
                    .and_then(|client| {
                        let mut request = client.post(&endpoint).json(&request_body);
                        if !access_token.is_empty() {
                            request = request.header("x-eocut-token", &access_token);
                        }
                        request.send().map_err(|error| error.to_string())
                    })
                    .and_then(|response| {
                        let status = response.status();
                        if !status.is_success() {
                            return Err(format!("Servidor EO AI respondeu HTTP {status}."));
                        }
                        response.json::<serde_json::Value>().map_err(|error| error.to_string())
                    });

                let result = response.and_then(|value| {
                    let summary = value.get("summary")
                        .and_then(|value| value.as_str())
                        .unwrap_or("Plano de edição recebido.")
                        .to_string();
                    let actions = value.get("actions")
                        .and_then(|value| value.as_array())
                        .cloned()
                        .ok_or_else(|| "O servidor não retornou uma lista de ações válida.".to_string())?;
                    Ok((summary, actions))
                });

                let _ = slint::invoke_from_event_loop(move || {
                    let mut state = app_state().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    match result {
                        Ok((summary, actions)) => {
                            let mut applied = 0usize;
                            let mut errors = Vec::new();
                            for action in actions.iter().take(30) {
                                let kind = action.get("type").and_then(|value| value.as_str()).unwrap_or("");
                                let value = action.get("value").and_then(|value| value.as_str()).unwrap_or("none");
                                let clip_id = action.get("clip_id").and_then(|value| value.as_u64()).unwrap_or(0);
                                let time_ms = action.get("time_ms").and_then(|value| value.as_u64()).unwrap_or(0);
                                let intensity = action.get("intensity").and_then(|value| value.as_f64()).unwrap_or(0.5) as f32;
                                let result = match kind {
                                    "animation" => state.project.add_animation_to_clip(clip_id, value),
                                    "effect" => match EffectKind::from_label(value) {
                                        Some(effect) => state.project.add_effect_to_clip(clip_id, effect, intensity),
                                        None => Err(eocut_core::ProjectError::UnknownPreset),
                                    },
                                    "split" => state.project.split_clip_at(clip_id, time_ms),
                                    "trim_start" => state.project.trim_clip_start(clip_id, time_ms),
                                    "trim_end" => state.project.trim_clip_end(clip_id, time_ms),
                                    "delete" => state.project.delete_clip(clip_id),
                                    "duplicate" => state.project.duplicate_clip(clip_id),
                                    "move" => state.project.move_clip(clip_id, time_ms),
                                    _ => Err(eocut_core::ProjectError::UnknownPreset),
                                };
                                match result {
                                    Ok(()) => applied += 1,
                                    Err(error) => errors.push(error.to_string()),
                                }
                            }
                            state.preview_dirty = true;
                            state.status = format!("{summary} {applied} ação(ões) aplicada(s). {}", errors.join(" "));
                        }
                        Err(error) => {
                            state.status = format!("Falha ao consultar EO AI: {error}");
                        }
                    }
                });
            });
            return;
        }

        let plan = interpret_prompt(prompt.as_str());
        let mut state = app_state().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut applied = 0usize;
        let mut failures = Vec::new();
        for action in &plan.actions {
            let result = match action {
                PromptAction::AddAnimation(label) => state.project.add_animation_preset(label),
                PromptAction::AddEffect(effect) => state.project.add_effect_to_last_clip(*effect, 0.5),
                PromptAction::SplitLastClip => state.project.split_last_clip(),
            };
            match result {
                Ok(()) => applied += 1,
                Err(error) => failures.push(error.to_string()),
            }
        }
        let mut message = if applied > 0 {
            format!("{} {} edição(ões) aplicada(s).", plan.summary, applied)
        } else {
            plan.summary
        };
        if plan.requires_generation {
            message.push_str(" Configure um servidor EO AI para usar o modelo generativo.");
        }
        if !failures.is_empty() {
            message.push_str(" Não foi possível aplicar: ");
            message.push_str(&failures.join(" "));
        }
        state.preview_dirty = true;
        state.status = message;
    });

    window.on_preview_project(move || {
        if let Ok(mut state) = app_state().lock() {
            state.is_playing = !state.is_playing;
            state.preview_dirty = true;
            state.status = if state.is_playing {
                "Reprodução da prévia iniciada.".into()
            } else {
                "Prévia pausada.".into()
            };
        }
    });

    window.on_export_project(move || {
        if let Ok(mut state) = app_state().lock() {
            state.status = "A exportação ainda não está disponível: falta integrar o motor de renderização.".into();
        }
    });

    let timer_window = weak_window.clone();
    let timer_state = state.clone();
    let refresh_timer = Timer::default();
    refresh_timer.start(TimerMode::Repeated, Duration::from_millis(350), move || {
        let Some(window) = timer_window.upgrade() else {
            return;
        };
        let state = timer_state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        window.set_status(state.status.clone().into());
        window.set_project_name(state.project.name.clone().into());
        window.set_media_count_label(
            format!("{} arquivo(s)", state.project.clip_count()).into(),
        );
        let video_count = state.project.tracks
            .iter()
            .find(|track| track.name == "Vídeo 1")
            .map(|track| track.clips.len())
            .unwrap_or(0);
        let audio_count = state.project.tracks
            .iter()
            .find(|track| track.name == "Áudio 1")
            .map(|track| track.clips.len())
            .unwrap_or(0);
        window.set_video_track_summary(
            if video_count == 0 {
                "Nenhum clipe de vídeo ou foto".into()
            } else {
                format!("{video_count} clipe(s) de vídeo/foto").into()
            }
        );
        window.set_audio_track_summary(
            if audio_count == 0 {
                "Nenhum clipe de áudio".into()
            } else {
                format!("{audio_count} clipe(s) de áudio").into()
            }
        );
        let summary = if state.recent_files.is_empty() {
            "Sua mídia importada aparecerá aqui.".to_string()
        } else {
            state.recent_files.iter().rev().take(5).cloned().collect::<Vec<_>>().join("\n")
        };
        window.set_media_list_text(summary.into());
    });

    // Render a real frame from image clips at ~30 FPS. Decoded source images
    // are cached so the editor does not decode the same file on every tick.
    let preview_window = weak_window.clone();
    let preview_state = state.clone();
    let preview_timer = Timer::default();
    preview_timer.start(TimerMode::Repeated, Duration::from_millis(33), move || {
        let Some(window) = preview_window.upgrade() else {
            return;
        };

        let (clip, local_time, project_width, project_height) = {
            let mut state = preview_state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.is_playing {
                state.playhead_ms = state.playhead_ms.saturating_add(33);
                let duration = state.project.timeline_duration_ms();
                if duration > 0 && state.playhead_ms >= duration {
                    state.playhead_ms = 0;
                    state.is_playing = false;
                    state.preview_dirty = true;
                    state.status = "Reprodução concluída.".into();
                }
            }

            if !state.preview_dirty && !state.is_playing {
                return;
            }
            state.preview_dirty = false;

            let playhead = state.playhead_ms;
            let selected = state.project.tracks
                .iter()
                .filter(|track| track.name != "Áudio 1")
                .flat_map(|track| track.clips.iter())
                .find(|clip| playhead >= clip.timeline_start_ms && playhead < clip.timeline_end_ms())
                .cloned()
                .or_else(|| {
                    if playhead == 0 {
                        state.project.tracks.iter()
                            .filter(|track| track.name != "Áudio 1")
                            .flat_map(|track| track.clips.iter())
                            .next()
                            .cloned()
                    } else {
                        None
                    }
                });

            let Some(clip) = selected else {
                window.set_playback_label(if state.is_playing { "Ⅱ Pausar".into() } else { "▶ Reproduzir".into() });
                return;
            };
            if clip.kind != MediaKind::Image {
                state.status = "A prévia animada já renderiza imagens. A decodificação de vídeo ainda será integrada.".into();
                window.set_playback_label(if state.is_playing { "Ⅱ Pausar".into() } else { "▶ Reproduzir".into() });
                return;
            }

            (
                clip.clone(),
                playhead.saturating_sub(clip.timeline_start_ms),
                state.project.width,
                state.project.height,
            )
        };

        let decoded = {
            let cached = preview_state.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .preview_cache
                .get(&clip.source)
                .cloned();
            match cached {
                Some(image) => image,
                None => match decode_image(&clip.source) {
                    Ok(image) => {
                        let image = Arc::new(image);
                        preview_state.lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .preview_cache
                            .insert(clip.source.clone(), image.clone());
                        image
                    }
                    Err(error) => {
                        if let Ok(mut state) = preview_state.lock() {
                            state.status = error;
                        }
                        window.set_preview_image(slint::Image::default());
                        return;
                    }
                },
            }
        };

        match render_decoded_image_frame(
            &decoded,
            &clip,
            local_time,
            project_width,
            project_height,
            480,
            270,
        ) {
            Ok(frame) => {
                let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    &frame.pixels,
                    frame.width,
                    frame.height,
                );
                window.set_preview_image(slint::Image::from_rgba8(pixels));
            }
            Err(error) => {
                if let Ok(mut state) = preview_state.lock() {
                    state.status = error;
                }
            }
        }

        let state = preview_state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        window.set_playback_label(if state.is_playing { "Ⅱ Pausar".into() } else { "▶ Reproduzir".into() });
        window.set_playhead_label(format!("{:.2}s", state.playhead_ms as f32 / 1_000.0).into());
    });

    if let Err(error) = window.run() {
        eprintln!("Erro ao executar a janela do EoCut: {error:?}");
    }
}

fn save_project(project: &Project) -> Result<PathBuf, String> {
    let base = storage_directory()?;
    let projects_dir = base.join("projects");
    std::fs::create_dir_all(&projects_dir)
        .map_err(|error| format!("falha ao criar pasta de projetos: {error}"))?;

    let safe_name = project
        .name
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() || character == '-' { character } else { '_' })
        .collect::<String>();
    let filename = if safe_name.is_empty() {
        "projeto".to_string()
    } else {
        safe_name
    };
    let path = projects_dir.join(format!("{filename}.eocut"));
    let json = project.to_json().map_err(|error| error.to_string())?;
    std::fs::write(&path, json).map_err(|error| format!("falha ao gravar projeto: {error}"))?;
    Ok(path)
}

fn storage_directory() -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        return ANDROID_APP
            .get()
            .and_then(|app| app.internal_data_path())
            .ok_or_else(|| "o Android não informou a pasta privada do aplicativo".to_string());
    }

    #[cfg(not(target_os = "android"))]
    {
        std::env::current_dir().map_err(|error| error.to_string())
    }
}

#[cfg(target_os = "android")]
fn request_android_media_picker() {
    let Some(app) = ANDROID_APP.get().cloned() else {
        if let Ok(mut state) = app_state().lock() {
            state.status = "O seletor de arquivos não foi inicializado.".into();
        }
        return;
    };

    app.run_on_java_main_thread(Box::new(move || {
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as _) };
        let Ok(vm) = vm else {
            if let Ok(mut state) = app_state().lock() {
                state.status = "Não foi possível conectar ao Android.".into();
            }
            return;
        };

        let result = vm.attach_current_thread(|env| {
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as _) };
            env.call_method(&activity, "requestMediaPicker", "()V", &[])?;
            Ok::<(), jni::errors::Error>(())
        });

        if result.is_err() {
            if let Ok(mut state) = app_state().lock() {
                state.status = "Não foi possível abrir a galeria do Android.".into();
            }
        }
    }));
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_eouser_eocut_EoCutActivity_nativeOnMediaPicked(
    mut env: JNIEnv,
    _class: JClass,
    path: JString,
    mime_type: JString,
    display_name: JString,
    duration_ms: jni::sys::jlong,
) {
    let path: String = env.get_string(&path).map(|value| value.into()).unwrap_or_default();
    let mime_type: String = env.get_string(&mime_type).map(|value| value.into()).unwrap_or_default();
    let display_name: String = env.get_string(&display_name).map(|value| value.into()).unwrap_or_default();

    if path.is_empty() {
        set_import_error("O Android retornou um caminho vazio.");
        return;
    }

    let kind = if mime_type.starts_with("image/") {
        MediaKind::Image
    } else if mime_type.starts_with("audio/") {
        MediaKind::Audio
    } else {
        MediaKind::Video
    };

    let mut state = app_state().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let actual_duration = if duration_ms > 0 { duration_ms as u64 } else { 5_000 };
    match state.project.add_media(path, display_name.clone(), kind, actual_duration) {
        Ok(_) => {
            state.recent_files.push(display_name.clone());
            state.preview_dirty = true;
            state.status = format!("Importado: {display_name} ({:.2}s).", actual_duration as f32 / 1_000.0);
        }
        Err(error) => state.status = format!("Falha ao adicionar mídia: {error}"),
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_eouser_eocut_EoCutActivity_nativeOnMediaError(
    mut env: JNIEnv,
    _class: JClass,
    message: JString,
) {
    let message: String = env.get_string(&message).map(|value| value.into()).unwrap_or_default();
    set_import_error(&message);
}

#[cfg(target_os = "android")]
fn set_import_error(message: &str) {
    if let Ok(mut state) = app_state().lock() {
        state.status = format!("Falha na importação: {message}");
    }
}
