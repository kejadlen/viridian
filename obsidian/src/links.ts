import { Prec } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { editorLivePreviewField } from "obsidian";
import type ViriPlugin from "./main";

const SCHEME = "viri:";

// Internal links get Obsidian's own click handling and hover previews.
export function rewriteReadingLinks(plugin: ViriPlugin, el: HTMLElement) {
  const links = el.querySelectorAll<HTMLAnchorElement>(
    `a[href^="${SCHEME}"], a[data-href^="${SCHEME}"]`,
  );
  for (const a of links) {
    const target = a.getAttribute("data-href") ?? a.getAttribute("href") ?? "";
    const id = target.slice(SCHEME.length);
    const file = plugin.fileForId(id);
    a.removeClass("external-link");
    a.removeAttribute("target");
    if (file === null) {
      a.addClass("viri-unresolved");
      a.setAttr("title", `Node ${id} has no body in this vault`);
      a.addEventListener("click", (event) => {
        event.preventDefault();
        void plugin.openNode(id, event);
      });
    } else {
      a.addClass("internal-link");
      a.setAttr("data-href", file.path);
      a.setAttr("href", file.path);
    }
  }
}

const LINK = /\[[^\]]*\]\(viri:([^)\s]+)\)|<viri:([^>\s]+)>/g;

function linkAt(view: EditorView, pos: number): { id: string; from: number; to: number } | null {
  const line = view.state.doc.lineAt(pos);
  for (const match of line.text.matchAll(LINK)) {
    const from = line.from + match.index;
    const to = from + match[0].length;
    if (pos >= from && pos <= to) return { id: match[1] ?? match[2] ?? "", from, to };
  }
  return null;
}

// A link the cursor is inside shows as source, so a plain click there edits it.
export function liveLinkClicks(plugin: ViriPlugin) {
  const target = (event: MouseEvent, view: EditorView) => {
    if (event.button !== 0) return null;
    const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
    if (pos === null) return null;
    const link = linkAt(view, pos);
    if (link === null) return null;

    const modded = event.metaKey || event.ctrlKey;
    if (modded) return link;
    if (!view.state.field(editorLivePreviewField, false)) return null;
    const editing = view.state.selection.ranges.some((r) => r.from <= link.to && r.to >= link.from);
    return editing ? null : link;
  };

  return Prec.highest(
    EditorView.domEventHandlers({
      mousedown(event, view) {
        if (target(event, view) === null) return false;
        event.preventDefault();
        return true;
      },
      click(event, view) {
        const link = target(event, view);
        if (link === null) return false;
        event.preventDefault();
        void plugin.openNode(link.id, event);
        return true;
      },
    }),
  );
}
