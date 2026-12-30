export interface Env {
  OPENAI_API_KEY: string;
  EOCUT_ACCESS_TOKEN: string;
  OPENAI_MODEL?: string;
}

const animationPresets = [
  "Fade In", "Fade Out", "Zoom In", "Zoom Out", "Deslizar",
  "Girar", "Tremor", "Quicar", "Corrida (Tween)",
] as const;

const effectPresets = [
  "Brilho", "Contraste", "Saturação", "Preto e branco",
  "Sépia", "Desfoque", "Vinheta",
] as const;

const responseSchema = {
  type: "object",
  additionalProperties: false,
  properties: {
    summary: { type: "string" },
    actions: {
      type: "array",
      items: {
        type: "object",
        additionalProperties: false,
        properties: {
          type: { type: "string", enum: ["animation", "effect", "split", "trim_start", "trim_end", "delete", "duplicate", "move"] },
          value: { type: "string", enum: [...animationPresets, ...effectPresets, "none"] },
          clip_id: { type: "integer", minimum: 0 },
          time_ms: { type: "integer", minimum: 0 },
          intensity: { type: "number", minimum: 0, maximum: 1 },
        },
        required: ["type", "value", "clip_id", "time_ms", "intensity"],
      },
    },
  },
  required: ["summary", "actions"],
};

const systemPrompt = "Você é o EO AI, agente de edição do EoCut. " +
  "Converta pedidos em português ou inglês em uma sequência JSON de operações reais na timeline. " +
  "Escolha os clipes usando exatamente os IDs que aparecem no contexto; nunca invente IDs. " +
  "Operações: animation (presets " + animationPresets.join(", ") +
  "); effect (efeitos " + effectPresets.join(", ") +
  "); split (divide no deslocamento local time_ms); trim_start (remove time_ms do começo); " +
  "trim_end (remove time_ms do final); delete (remove); duplicate (duplica após o original); " +
  "move (move para a posição absoluta time_ms na timeline). " +
  "Para animation/effect, informe clip_id. Para split e trims, informe também time_ms. " +
  "Para delete/duplicate use time_ms=0. Para move, time_ms é a nova posição em milissegundos. " +
  "Use value none nas operações estruturais; intensity de 0 a 1. Combine até 30 ações. " +
  "Não diga que fez algo fora desta lista. Ainda não há decodificação/exportação real de vídeo e áudio, " +
  "texto/legendas, geração de novos quadros de personagens, remoção de fundo ou transições. " +
  "Se o pedido exigir recurso ausente, explique isso no summary sem fingir que concluiu. " +
  "Se não houver clipes, peça que a pessoa importe mídia. Prefira edições não destrutivas quando possível.";

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "access-control-allow-origin": "*",
      "access-control-allow-methods": "POST, OPTIONS",
      "access-control-allow-headers": "content-type, x-eocut-token",
      "cache-control": "no-store",
    },
  });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method === "OPTIONS") return json({ ok: true });
    if (request.method !== "POST") return json({ error: "Use POST." }, 405);
    if (!env.OPENAI_API_KEY || !env.EOCUT_ACCESS_TOKEN) {
      return json({ error: "EO AI backend is not configured." }, 503);
    }

    const suppliedToken = request.headers.get("x-eocut-token") ?? "";
    if (suppliedToken.length < 24 || suppliedToken !== env.EOCUT_ACCESS_TOKEN) {
      return json({ error: "Unauthorized." }, 401);
    }

    let body: { prompt?: unknown; project?: unknown };
    try {
      body = await request.json() as { prompt?: unknown; project?: unknown };
    } catch {
      return json({ error: "Invalid JSON body." }, 400);
    }

    const prompt = typeof body.prompt === "string" ? body.prompt.trim() : "";
    if (!prompt || prompt.length > 3000) {
      return json({ error: "Prompt must contain 1 to 3000 characters." }, 400);
    }

    const project = body.project && typeof body.project === "object"
      ? JSON.stringify(body.project).slice(0, 12000)
      : "{}";

    const upstream = await fetch("https://api.openai.com/v1/responses", {
      method: "POST",
      headers: {
        authorization: "Bearer " + env.OPENAI_API_KEY,
        "content-type": "application/json",
      },
      body: JSON.stringify({
        model: env.OPENAI_MODEL || "gpt-4o-mini",
        input: [
          { role: "system", content: systemPrompt },
          { role: "user", content: "Pedido: " + prompt + "\n\nContexto do projeto (metadados, sem arquivos): " + project },
        ],
        text: {
          format: {
            type: "json_schema",
            name: "eocut_edit_plan",
            strict: true,
            schema: responseSchema,
          },
        },
      }),
    });

    if (!upstream.ok) {
      const details = await upstream.text();
      return json({ error: "AI provider request failed.", details: details.slice(0, 1000) }, 502);
    }

    const response = await upstream.json() as {
      output?: Array<{ content?: Array<{ type?: string; text?: string }> }>;
    };
    const outputText = response.output
      ?.flatMap((item) => item.content ?? [])
      .find((item) => item.type === "output_text")?.text;

    if (!outputText) return json({ error: "AI provider returned no structured output." }, 502);

    let plan: { summary: string; actions: Array<{ type: string; value: string; clip_id: number; time_ms: number; intensity: number }> };
    try {
      plan = JSON.parse(outputText);
    } catch {
      return json({ error: "AI provider returned malformed JSON." }, 502);
    }

    const actions = Array.isArray(plan.actions) ? plan.actions.slice(0, 30) : [];
    const validActions = actions.filter((action) => {
      if (!action || typeof action !== "object") return false;
      const clipId = Number(action.clip_id);
      const timeMs = Number(action.time_ms);
      if (!Number.isSafeInteger(clipId) || clipId < 0) return false;
      if (!Number.isSafeInteger(timeMs) || timeMs < 0) return false;
      if (action.type === "animation") return clipId > 0 && animationPresets.includes(action.value as typeof animationPresets[number]);
      if (action.type === "effect") return clipId > 0 && effectPresets.includes(action.value as typeof effectPresets[number]);
      if (action.type === "split" || action.type === "trim_start" || action.type === "trim_end") return clipId > 0 && timeMs > 0 && action.value === "none";
      if (action.type === "delete" || action.type === "duplicate") return clipId > 0 && timeMs === 0 && action.value === "none";
      if (action.type === "move") return clipId > 0 && action.value === "none";
      return false;
    }).map((action) => ({
      type: action.type,
      value: action.value,
      clip_id: Number(action.clip_id),
      time_ms: Number(action.time_ms),
      intensity: Math.max(0, Math.min(1, Number(action.intensity) || 0.5)),
    }));

    return json({
      summary: typeof plan.summary === "string" ? plan.summary.slice(0, 500) : "Plano de edição recebido.",
      actions: validActions,
    });
  },
};
