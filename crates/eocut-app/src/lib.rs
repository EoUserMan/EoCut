use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use eocut_core::{interpret_prompt, EffectKind, MediaKind, Project, PromptAction};
use slint::{Timer, TimerMode};

slint::include_modules!();

#[derive(Debug, Clone)]
struct AppState {
    project: Project,
    status: String,
    recent_files: Vec<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            project: Project::new("Meu primeiro vídeo"),
            status: "Importe vídeos, fotos ou áudio para começar.".into(),
            recent_files: Vec::new(),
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
            state.status = "Novo projeto criado.".into();
        });
    }

    {
        let state = state.clone();
        window.on_apply_effect(move |label| {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match EffectKind::from_label(label.as_str()) {
                Some(effect) => match state.project.add_effect_to_last_clip(effect, 0.5) {
                    Ok(()) => state.status = format!("Efeito {label} adicionado ao último clipe."),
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
                Ok(()) => state.status = format!("Animação {label} adicionada ao último clipe."),
                Err(error) => state.status = error.to_string(),
            }
        });
    }

    {
        let state = state.clone();
        window.on_split_last_clip(move || {
            let mut state = state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match state.project.split_last_clip() {
                Ok(()) => state.status = "Último clipe dividido ao meio.".into(),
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

    window.on_apply_prompt(move |prompt| {
        let plan = interpret_prompt(prompt.as_str());
        let mut state = app_state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut applied = 0usize;
        let mut failures = Vec::new();

        for action in &plan.actions {
            let result = match action {
                PromptAction::AddAnimation(label) => {
                    state.project.add_animation_preset(label)
                }
                PromptAction::AddEffect(effect) => {
                    state.project.add_effect_to_last_clip(*effect, 0.5)
                }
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
            message.push_str(" Para gerar poses, imagens ou vídeo novos, ainda falta conectar um provedor de IA generativa.");
        }
        if !failures.is_empty() {
            message.push_str(" Não foi possível aplicar: ");
            message.push_str(&failures.join(" "));
        }

        state.status = message;
    });

    window.on_preview_project(move || {
        if let Ok(mut state) = app_state().lock() {
            state.status = "A prévia real será ativada junto com o decodificador de vídeo.".into();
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
    match state.project.add_media(path, display_name.clone(), kind, 5_000) {
        Ok(_) => {
            state.recent_files.push(display_name.clone());
            state.status = format!("Importado: {display_name}. Duração provisória de 5 segundos até a leitura do arquivo.");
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
