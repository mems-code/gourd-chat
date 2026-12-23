/** 按模型 ID 前缀补齐厂商分组和默认能力（设计文档 6.2） */

export interface ModelMeta {
  id: string;
  vendor: string;
  reasoning: boolean;
  vision: boolean;
}

interface Rule {
  vendor: string;
  match: (id: string) => boolean;
  reasoning: (id: string) => boolean;
  vision: boolean;
}

const starts = (...prefixes: string[]) => (id: string) => prefixes.some((p) => id.startsWith(p));
const always = () => true;
const never = () => false;

/** 顺序就是选择器里分组的顺序，"其他"永远在最后 */
const RULES: Rule[] = [
  { vendor: "Anthropic", match: starts("claude-"), reasoning: always, vision: true },
  {
    vendor: "OpenAI",
    match: starts("gpt-", "o1", "o3", "o4"),
    reasoning: starts("o1", "o3", "o4"),
    vision: true,
  },
  { vendor: "Google", match: starts("gemini-"), reasoning: always, vision: true },
  {
    vendor: "DeepSeek",
    match: starts("deepseek-"),
    reasoning: (id) => id.includes("reasoner") || id.includes("r1"),
    vision: false,
  },
  { vendor: "通义千问", match: starts("qwen"), reasoning: never, vision: false },
  { vendor: "智谱", match: starts("glm-"), reasoning: never, vision: false },
  { vendor: "月之暗面", match: starts("kimi-", "moonshot-"), reasoning: never, vision: false },
];

export const OTHER_VENDOR = "其他";
const VENDOR_ORDER = [...RULES.map((r) => r.vendor), OTHER_VENDOR];

export function describeModel(id: string): ModelMeta {
  const lower = id.toLowerCase();
  const rule = RULES.find((r) => r.match(lower));
  if (!rule) return { id, vendor: OTHER_VENDOR, reasoning: false, vision: false };
  return { id, vendor: rule.vendor, reasoning: rule.reasoning(lower), vision: rule.vision };
}

export interface ModelGroup {
  vendor: string;
  models: ModelMeta[];
}

/** 按厂商分组并按关键词过滤（不区分大小写，匹配 ID 或厂商名） */
export function groupModels(ids: string[], keyword = ""): ModelGroup[] {
  const kw = keyword.trim().toLowerCase();
  const groups = new Map<string, ModelMeta[]>();
  for (const id of ids) {
    const meta = describeModel(id);
    if (kw && !id.toLowerCase().includes(kw) && !meta.vendor.toLowerCase().includes(kw)) continue;
    const list = groups.get(meta.vendor) ?? [];
    list.push(meta);
    groups.set(meta.vendor, list);
  }
  return VENDOR_ORDER.filter((v) => groups.has(v)).map((vendor) => ({
    vendor,
    models: groups.get(vendor)!.sort((a, b) => a.id.localeCompare(b.id)),
  }));
}
