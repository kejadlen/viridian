import { parse, type Node as KdlNode, type Value } from "kdljs";

export type Component = KdlNode;

export interface VNode {
  id: string;
  slug: string;
  created: string;
  components: Component[];
}

export interface Garden {
  name: string;
  nodes: Map<string, VNode>;
}

export function parseGarden(text: string): Garden {
  const { errors, output } = parse(text);
  if (errors.length > 0 || output === undefined) {
    const first = errors[0];
    const line = first?.token?.startLine;
    // Chevrotain reports an error at end of input as line -1 or NaN.
    const where = line !== undefined && line > 0 ? ` at line ${line}` : "";
    throw new Error(`viri.kdl doesn't parse${where}: ${first?.message ?? "no output"}`);
  }

  let name = "";
  const nodes = new Map<string, VNode>();
  for (const top of output) {
    if (top.name === "garden") {
      name = formatValue(top.values[0] ?? "");
    } else if (top.name === "node") {
      const node = toNode(top);
      nodes.set(node.id, node);
    }
  }
  return { name, nodes };
}

function toNode(block: KdlNode): VNode {
  const node: VNode = {
    id: formatValue(block.values[0] ?? ""),
    slug: "",
    created: "",
    components: [],
  };
  for (const child of block.children) {
    if (child.name === "slug") node.slug = formatValue(child.values[0] ?? "");
    else if (child.name === "created") node.created = formatValue(child.values[0] ?? "");
    else node.components.push(child);
  }
  return node;
}

// A list may be split across several lines of the same name.
export function listValues(node: VNode, name: string): string[] {
  return node.components
    .filter((c) => c.name === name)
    .flatMap((c) => c.values.map(formatValue));
}

export function component(node: VNode, name: string): Component | undefined {
  return node.components.find((c) => c.name === name);
}

export function urlHref(node: VNode): string | undefined {
  const href = component(node, "url")?.children.find((c) => c.name === "href")?.values[0];
  return href === undefined || href === null ? undefined : formatValue(href);
}

export function referrers(garden: Garden, id: string, list: "parents" | "sources"): VNode[] {
  return [...garden.nodes.values()].filter((n) => listValues(n, list).includes(id));
}

export function formatValue(value: Value): string {
  if (value === null) return "#null";
  if (typeof value === "boolean") return `#${value}`;
  return String(value);
}
