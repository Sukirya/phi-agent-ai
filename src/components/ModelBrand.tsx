import { Show } from "solid-js";
import { Cpu } from "lucide-solid";
import openai from "@lobehub/icons-static-svg/icons/openai.svg";
import anthropic from "@lobehub/icons-static-svg/icons/anthropic.svg";
import deepseek from "@lobehub/icons-static-svg/icons/deepseek.svg";
import gemini from "@lobehub/icons-static-svg/icons/gemini.svg";
import qwen from "@lobehub/icons-static-svg/icons/qwen.svg";
import grok from "@lobehub/icons-static-svg/icons/grok.svg";
import moonshot from "@lobehub/icons-static-svg/icons/moonshot.svg";
import zhipu from "@lobehub/icons-static-svg/icons/zhipu.svg";
import meta from "@lobehub/icons-static-svg/icons/meta.svg";
import mistral from "@lobehub/icons-static-svg/icons/mistral.svg";

const brands = [
  [/^(gpt|chatgpt|o[134](?:-|$))|openai/i, openai],
  [/claude|anthropic/i, anthropic],
  [/deepseek/i, deepseek],
  [/gemini|gemma|google/i, gemini],
  [/qwen|qwq|alibaba/i, qwen],
  [/grok|xai/i, grok],
  [/kimi|moonshot/i, moonshot],
  [/glm|zhipu/i, zhipu],
  [/llama|meta/i, meta],
  [/mistral|mixtral|codestral|devstral/i, mistral],
] as const;

export function modelBrand(model: string): string | undefined {
  return brands.find(([pattern]) => pattern.test(model.split("/").pop() ?? model))?.[1];
}

export function ModelBrand(props: { model: string }) {
  return (
    <span class="model-brand" aria-hidden="true">
      <Show when={modelBrand(props.model)} fallback={<Cpu />}>
        {(src) => <img src={src()} alt="" />}
      </Show>
    </span>
  );
}
