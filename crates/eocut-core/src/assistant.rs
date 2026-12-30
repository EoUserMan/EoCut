//! Natural-language shortcut interpreter for common EoCut edits.
//!
//! This is a deterministic on-device command layer, not a hosted generative model.
//! It turns supported Portuguese/English phrases into editable project operations.
//! A remote AI provider can later produce the same PromptAction representation.

use crate::EffectKind;

#[derive(Debug, Clone, PartialEq)]
pub enum PromptAction {
    AddAnimation(&'static str),
    AddEffect(EffectKind),
    SplitLastClip,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PromptPlan {
    pub actions: Vec<PromptAction>,
    pub summary: String,
    /// True when the prompt asks for newly generated visual/audio content that
    /// cannot be produced by keyframes and existing source media alone.
    pub requires_generation: bool,
}

fn contains_any(text: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| text.contains(term))
}

fn push_animation(actions: &mut Vec<PromptAction>, label: &'static str) {
    let action = PromptAction::AddAnimation(label);
    if !actions.contains(&action) {
        actions.push(action);
    }
}

/// Converts a natural-language request into a small, editable local edit plan.
///
/// Supported examples:
/// - "faça Baldi correndo estilo tweenslop" -> looping run-cycle tween
/// - "coloque zoom e tremor" -> zoom and shake keyframes
/// - "deixe em preto e branco e aumente o contraste" -> two effects
/// - "divida o último clipe" -> split operation
pub fn interpret_prompt(prompt: &str) -> PromptPlan {
    let text = prompt.trim().to_lowercase();
    let mut actions = Vec::new();

    if text.is_empty() {
        return PromptPlan {
            actions,
            summary: "Digite o que deseja editar.".into(),
            requires_generation: false,
        };
    }

    if contains_any(&text, &["correndo", "correr", "corrida", "running", "run cycle"]) {
        push_animation(&mut actions, "Corrida (Tween)");
    }
    if contains_any(&text, &["tremor", "tremer", "shake", "sacudir", "balançar"]) {
        push_animation(&mut actions, "Tremor");
    }
    if contains_any(&text, &["quicar", "pular", "salto", "bounce"]) {
        push_animation(&mut actions, "Quicar");
    }
    if contains_any(&text, &["fade in", "aparecer suavemente", "surgir suavemente"]) {
        push_animation(&mut actions, "Fade In");
    }
    if contains_any(&text, &["fade out", "desaparecer suavemente", "sumir suavemente"]) {
        push_animation(&mut actions, "Fade Out");
    }
    let asks_zoom_out = contains_any(&text, &["zoom out", "afastar"]);
    if asks_zoom_out {
        push_animation(&mut actions, "Zoom Out");
    } else if contains_any(&text, &["zoom in", "aproximar", "dar zoom", "zoom"]) {
        push_animation(&mut actions, "Zoom In");
    }
    if contains_any(&text, &["deslizar", "slide", "entrar pela esquerda"]) {
        push_animation(&mut actions, "Deslizar");
    }
    if contains_any(&text, &["girar", "rotação", "rotacionar", "rotate"]) {
        push_animation(&mut actions, "Girar");
    }

    if contains_any(&text, &["preto e branco", "preto-e-branco", "sem cor", "grayscale", "p&b"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Grayscale));
    }
    if contains_any(&text, &["contraste"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Contrast));
    }
    if contains_any(&text, &["saturação", "saturacao", "mais colorido", "cores vibrantes"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Saturation));
    }
    if contains_any(&text, &["brilho", "mais claro", "clarear"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Brightness));
    }
    if contains_any(&text, &["sépi", "sepia"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Sepia));
    }
    if contains_any(&text, &["desfoque", "desfocar", "blur"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Blur));
    }
    if contains_any(&text, &["vinheta", "vignette"]) {
        actions.push(PromptAction::AddEffect(EffectKind::Vignette));
    }

    if contains_any(&text, &["divida", "dividir", "corte ao meio", "split"]) {
        actions.push(PromptAction::SplitLastClip);
    }

    let requires_generation = contains_any(
        &text,
        &[
            "baldi",
            "personagem",
            "gere ",
            "gerar ",
            "crie ",
            "criar ",
            "desenhe ",
            "remova o fundo",
            "remover o fundo",
            "legenda automática",
            "dublagem",
            "voz artificial",
            "gere uma imagem",
            "gere um vídeo",
        ],
    );

    let summary = if actions.is_empty() {
        "Ainda não reconheço essa edição como comando local. A IA generativa completa precisa ser conectada a um provedor.".into()
    } else {
        format!("Encontrei {} ação(ões) de edição para aplicar.", actions.len())
    };

    PromptPlan {
        actions,
        summary,
        requires_generation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baldi_running_prompt_creates_a_tween_and_marks_generation_need() {
        let plan = interpret_prompt("Faça Baldi correndo estilo tweenslop");
        assert!(plan.actions.contains(&PromptAction::AddAnimation("Corrida (Tween)")));
        assert!(plan.requires_generation);
    }

    #[test]
    fn prompt_can_combine_effects_and_animation() {
        let plan = interpret_prompt("Aplique preto e branco, contraste e zoom");
        assert!(plan.actions.contains(&PromptAction::AddEffect(EffectKind::Grayscale)));
        assert!(plan.actions.contains(&PromptAction::AddEffect(EffectKind::Contrast)));
        assert!(plan.actions.contains(&PromptAction::AddAnimation("Zoom In")));
    }

    #[test]
    fn zoom_out_does_not_also_add_zoom_in() {
        let plan = interpret_prompt("Faça zoom out");
        assert!(plan.actions.contains(&PromptAction::AddAnimation("Zoom Out")));
        assert!(!plan.actions.contains(&PromptAction::AddAnimation("Zoom In")));
    }

    #[test]
    fn blank_prompt_has_no_actions() {
        let plan = interpret_prompt("   ");
        assert!(plan.actions.is_empty());
        assert!(!plan.requires_generation);
    }
}
