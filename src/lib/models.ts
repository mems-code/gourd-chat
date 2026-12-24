/** 按模型 ID 前缀补齐厂商分组、默认能力和思考档位（设计文档 6.2） */

/** 思考档位，原样作为 reasoning_effort 发给 new-api */
export type Effort = "low" | "medium" | "high" | "xhigh" | "max";

export interface ModelMeta {
  id: string;
  vendor: string;
  reasoning: boolean;
  vision: boolean;
  /** 可选的思考档位，空数组表示不显示档位选择 */
  efforts: Effort[];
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

/**
 * 思考档位表（docs/Claude思考档位计划.md 第 1 节）：只放 new-api 和 kiro.rs 两层都能生效的档位，
 * 只有 Claude。服务端改了支持范围时这里要跟着改。
 */
const EFFORT_TABLE: { prefixes: string[]; efforts: Effort[] }[] = [
  {
    prefixes: ["claude-opus-5", "claude-sonnet-5", "claude-haiku-5", "claude-opus-4-8", "claude-opus-4-7", "claude-fable-5", "claude-mythos-5"],
    efforts: ["low", "medium", "high", "xhigh", "max"],
  },
  { prefixes: ["claude-opus-4-6", "claude-sonnet-4-6"], efforts: ["low", "medium", "high", "max"] },
];

/** 模型名自带思考设置时 new-api 以模型名为准，请求里的档位不生效，所以不给选 */
const PRESET_SUFFIXES = ["-thinking", "-nothinking", "-none", "-minimal", "-low", "-medium", "-high", "-xhigh", "-max"];

function effortsOf(lower: string): Effort[] {
  const id = lower.replace(/\./g, "-");
  if (id.includes("@") || PRESET_SUFFIXES.some((s) => id.endsWith(s))) return [];
  return EFFORT_TABLE.find((r) => r.prefixes.some((p) => id.startsWith(p)))?.efforts ?? [];
}

export function describeModel(id: string): ModelMeta {
  const lower = id.toLowerCase();
  const rule = RULES.find((r) => r.match(lower));
  if (!rule) return { id, vendor: OTHER_VENDOR, reasoning: false, vision: false, efforts: [] };
  return { id, vendor: rule.vendor, reasoning: rule.reasoning(lower), vision: rule.vision, efforts: effortsOf(lower) };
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
