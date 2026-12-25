import type { AccountGroup } from "./groupCache";

export type ModelKind = "text" | "image" | "video";
export type ModelGroupKey = { id: number; name: string; status: string; group?: string | null; group_id?: number | null };
export type ModelChoice = { model: string; groupId: string | null; keyId?: number };

export function keyGroup(key: ModelGroupKey, platform: string): string | null {
  if (platform === "subapi") return key.group_id == null ? null : String(key.group_id);
  // New API 的 auto Key 会跨分组路由，模型选择器仍从默认分组开始展示可用模型。
  return key.group === "auto" ? null : key.group || "default";
}

export function initialGroup(groups: AccountGroup[], current: string | null) {
  return groups.find(group => group.id === current)
    ?? groups.find(group => group.name.toLowerCase() === "default")
    ?? groups.find(group => group.recommended)
    ?? groups[0];
}

export function modelKind(id: string): ModelKind | "other" {
  const name = id.toLowerCase();
  if (/video|sora|veo|kling|wan|seedance|minimax-h3|ltx|hunyuan|sd2\.5|muze|^muse-/.test(name)) return "video";
  if (/image|dall-e|flux|midjourney|stable-diffusion|sdxl|imagen|ideogram/.test(name)) return "image";
  if (/audio|tts|embedding|realtime|whisper|dubbing|transcribe|moderation|auto-review|reserve/.test(name)) return "other";
  return "text";
}

export function supportsModel(platform: string, kind: ModelKind, id: string, detected = modelKind(id)) {
  return detected === kind
    && (platform !== "subapi" || kind !== "video" || ["minimax-h3", "grok-imagine-video-1.5"].includes(id));
}

export function selectableGroupModels(platform: string, kind: ModelKind, ids: string[], current: string[] = [],
  kinds?: ReadonlyMap<string, ModelKind | "other">) {
  return [...new Set([...current, ...ids])].filter(id => supportsModel(platform, kind, id, kinds?.get(id)));
}

const FEATURED_MODELS: Record<ModelKind, readonly string[]> = {
  text: [
    "gpt-6.1-sol",
    "gpt-6.2-astra",
    "claude-opus-5-6",
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "gpt-5.6-sol",
    "gpt-6.2-sol",
    "gemini-4-neon",
    "deepseek-v4.1-flash",
  ],
  image: ["gpt-image-2.6-sunburst", "gpt-image-2.5-sunburst", "gpt-image-2.6-flare", "gpt-image-2"],
  video: ["minimax-h3-x", "minimax-h3", "seedance-2.6", "grok-imagine-video-1.5"],
};

/** 组内模型排序：当前默认置顶，其次主力推荐模型，其余保持原序。 */
export function sortModelsForDisplay(models: string[], kind: ModelKind, currentModel?: string): string[] {
  const featured = FEATURED_MODELS[kind];
  const rank = (id: string) => {
    if (currentModel && id === currentModel) return -1;
    const idx = featured.indexOf(id);
    return idx === -1 ? featured.length : idx;
  };
  return [...models].sort((a, b) => rank(a) - rank(b));
}

export type GroupModelEntry = {
  groupId: string;
  groupName: string;
  rateMultiplier?: number | null;
  model: string;
  description?: string | null;
};

/** 跨分组搜索：支持按模型名、分组名或模型说明匹配，多关键词空格分词（全部命中）。 */
export function filterGroupModelEntries(entries: GroupModelEntry[], rawQuery: string): GroupModelEntry[] {
  const terms = rawQuery.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return entries;
  return entries.filter(entry => {
    const haystack = `${entry.model} ${entry.groupName} ${entry.description ?? ""}`.toLowerCase();
    return terms.every(term => haystack.includes(term));
  });
}
