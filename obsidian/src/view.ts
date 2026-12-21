import { ItemView, type WorkspaceLeaf } from "obsidian";
import {
  formatValue,
  listValues,
  referrers,
  urlHref,
  type Component,
  type Garden,
  type VNode,
} from "./garden";
import type ViriPlugin from "./main";

export const VIEW_TYPE = "viri-metadata";

const POINTERS = new Set(["tags", "parents", "sources", "url"]);

export class MetadataView extends ItemView {
  private renders = 0;

  constructor(leaf: WorkspaceLeaf, private plugin: ViriPlugin) {
    super(leaf);
  }

  getViewType() {
    return VIEW_TYPE;
  }

  getDisplayText() {
    return "Viri metadata";
  }

  getIcon() {
    return "sprout";
  }

  async onOpen() {
    this.registerEvent(this.app.workspace.on("file-open", () => void this.refresh()));
    await this.refresh();
  }

  async refresh() {
    const render = ++this.renders;
    const file = this.app.workspace.getActiveFile();
    const result = file?.extension === "viri" ? this.plugin.gardenFor(file) : null;
    const loaded = result === null ? null : await result;
    // A newer refresh started while this one waited on viri.kdl.
    if (render !== this.renders) return;

    const el = this.contentEl;
    el.empty();
    el.addClass("viri-metadata");
    if (file === null || file.extension !== "viri") {
      el.createEl("p", { cls: "viri-empty", text: "Open a .viri file to see its metadata." });
      return;
    }
    if (loaded === null) {
      el.createEl("p", { cls: "viri-empty", text: "No viri.kdl beside this file." });
      return;
    }
    if ("error" in loaded) {
      el.createEl("p", { cls: "viri-error", text: loaded.error });
      return;
    }

    const id = file.basename.split(" ", 1)[0] ?? "";
    const node = loaded.garden.nodes.get(id);
    if (node === undefined) {
      el.createEl("p", { cls: "viri-error", text: `viri.kdl has no node ${id}.` });
      return;
    }
    this.renderNode(el, node, loaded.garden);
  }

  private renderNode(el: HTMLElement, node: VNode, garden: Garden) {
    el.createEl("h4", { text: node.slug });
    const dl = el.createEl("dl");
    this.row(dl, "id", (dd) => dd.createEl("code", { text: node.id }));
    this.row(dl, "created", (dd) => dd.setText(node.created));
    this.row(dl, "garden", (dd) => dd.setText(garden.name));

    const tags = listValues(node, "tags");
    if (tags.length > 0) {
      this.row(dl, "tags", (dd) => {
        for (const tag of tags) dd.createSpan({ cls: "viri-tag", text: tag });
      });
    }
    const href = urlHref(node);
    if (href !== undefined) this.row(dl, "url", (dd) => this.externalLink(dd, href, href));
    for (const list of ["parents", "sources"] as const) {
      const ids = listValues(node, list);
      if (ids.length > 0) this.row(dl, list, (dd) => this.nodeLinks(dd, ids, garden));
    }
    for (const c of node.components) {
      if (!POINTERS.has(c.name)) this.row(dl, c.name, (dd) => this.renderComponent(dd, c));
    }

    const entries = referrers(garden, node.id, "parents");
    if (entries.length > 0) {
      this.row(dl, "entries", (dd) => this.nodeLinks(dd, entries.map((n) => n.id), garden));
    }
    const citedBy = referrers(garden, node.id, "sources");
    if (citedBy.length > 0) {
      this.row(dl, "cited by", (dd) => this.nodeLinks(dd, citedBy.map((n) => n.id), garden));
    }
  }

  private row(dl: HTMLElement, term: string, fill: (dd: HTMLElement) => void) {
    dl.createEl("dt", { text: term });
    fill(dl.createEl("dd"));
  }

  // Covers recipe, quote, and components from newer builds alike.
  private renderComponent(dd: HTMLElement, c: Component) {
    if (c.values.length > 0) dd.createDiv({ text: c.values.map(formatValue).join(" ") });
    for (const [key, value] of Object.entries(c.properties)) {
      dd.createDiv({ text: `${key}=${formatValue(value)}` });
    }
    for (const child of c.children) {
      const line = dd.createDiv({ cls: "viri-field" });
      line.createSpan({ cls: "viri-field-name", text: child.name });
      line.appendText(` ${child.values.map(formatValue).join(" ")}`);
      if (child.children.length > 0) this.renderComponent(line, child);
    }
  }

  private nodeLinks(dd: HTMLElement, ids: string[], garden: Garden) {
    const list = dd.createEl("ul", { cls: "viri-links" });
    for (const id of ids) this.nodeLink(list.createEl("li"), id, garden);
  }

  private nodeLink(el: HTMLElement, id: string, garden: Garden) {
    const target = garden.nodes.get(id);
    const label = target?.slug || id;
    const file = this.plugin.fileForId(id);
    if (file !== null) {
      const a = el.createEl("a", { cls: "internal-link", text: label, href: file.path });
      a.addEventListener("click", (event) => {
        event.preventDefault();
        void this.plugin.openNode(id, event);
      });
      return;
    }
    // A url node usually has no body, so link to its page instead.
    const href = target === undefined ? undefined : urlHref(target);
    if (href !== undefined) {
      this.externalLink(el, label, href);
    } else {
      el.createSpan({ cls: "viri-unresolved", text: label, attr: { title: `Node ${id} has no body` } });
    }
  }

  private externalLink(el: HTMLElement, text: string, href: string) {
    el.createEl("a", { cls: "external-link", text, href, attr: { target: "_blank", rel: "noopener" } });
  }
}
