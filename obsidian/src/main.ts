import { Keymap, Notice, Plugin, TFile, type UserEvent } from "obsidian";
import { parseGarden, type Garden } from "./garden";
import { liveLinkClicks, rewriteReadingLinks } from "./links";
import { MetadataView, VIEW_TYPE } from "./view";

const GARDEN_FILE = "viri.kdl";

export type GardenResult = { garden: Garden } | { error: string };

export default class ViriPlugin extends Plugin {
  private gardens = new Map<string, Promise<GardenResult>>();

  async onload() {
    this.registerExtensions(["viri"], "markdown");
    this.registerView(VIEW_TYPE, (leaf) => new MetadataView(leaf, this));
    this.registerMarkdownPostProcessor((el) => rewriteReadingLinks(this, el));
    this.registerEditorExtension(liveLinkClicks(this));

    const { vault } = this.app;
    this.registerEvent(vault.on("modify", (file) => this.forgetGarden(file.path)));
    this.registerEvent(vault.on("create", (file) => this.forgetGarden(file.path)));
    this.registerEvent(vault.on("delete", (file) => this.forgetGarden(file.path)));
    this.registerEvent(
      vault.on("rename", (file, oldPath) => {
        this.forgetGarden(oldPath);
        this.forgetGarden(file.path);
      }),
    );

    this.addCommand({
      id: "show-metadata",
      name: "Show node metadata",
      callback: () => this.revealMetadata(),
    });
    this.app.workspace.onLayoutReady(() => this.revealMetadata(false));
  }

  async revealMetadata(focus = true) {
    const { workspace } = this.app;
    let leaf = workspace.getLeavesOfType(VIEW_TYPE)[0];
    if (leaf === undefined) {
      const right = workspace.getRightLeaf(false);
      if (right === null) return;
      await right.setViewState({ type: VIEW_TYPE });
      leaf = right;
    }
    if (focus) await workspace.revealLeaf(leaf);
  }

  // A node's garden is the viri.kdl beside its body.
  gardenFor(file: TFile): Promise<GardenResult> | null {
    const path = file.parent === null || file.parent.isRoot()
      ? GARDEN_FILE
      : `${file.parent.path}/${GARDEN_FILE}`;
    const kdl = this.app.vault.getFileByPath(path);
    if (kdl === null) return null;

    let result = this.gardens.get(path);
    if (result === undefined) {
      // viri rewrites viri.kdl outside Obsidian, so skip the cache.
      result = this.app.vault.read(kdl)
        .then((text) => ({ garden: parseGarden(text) }))
        .catch((err: unknown) => ({ error: `${path}: ${err instanceof Error ? err.message : String(err)}` }));
      this.gardens.set(path, result);
    }
    return result;
  }

  private forgetGarden(path: string) {
    if (path === GARDEN_FILE || path.endsWith(`/${GARDEN_FILE}`)) {
      this.gardens.delete(path);
      this.refreshViews();
    }
  }

  private refreshViews() {
    for (const leaf of this.app.workspace.getLeavesOfType(VIEW_TYPE)) {
      if (leaf.view instanceof MetadataView) void leaf.view.refresh();
    }
  }

  // viri finds a body by the id before the first space in its filename.
  fileForId(id: string): TFile | null {
    return this.app.vault.getFiles().find(
      (f) => f.extension === "viri" && f.basename.split(" ", 1)[0] === id,
    ) ?? null;
  }

  async openNode(id: string, event?: UserEvent) {
    const file = this.fileForId(id);
    if (file === null) {
      new Notice(`Node ${id} has no body in this vault.`);
      return;
    }
    await this.app.workspace.getLeaf(Keymap.isModEvent(event)).openFile(file);
  }
}
