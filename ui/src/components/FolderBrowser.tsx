import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api } from "../api";
import type { DirListing } from "../types";
import Modal from "./Modal";
import "../folders.css";

/**
 * Folder chooser for the machine running QRZero: standard places and drives on the left, the
 * folders of the current one on the right. Click selects, double-click (or Enter) opens, and the
 * path box takes a typed path.
 */
export default function FolderBrowser({ start, onPick, onClose }: { start: string; onPick: (dir: string) => void; onClose: () => void }) {
  const [here, setHere] = useState<DirListing | null>(null);
  const [typed, setTyped] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [error, setError] = useState("");
  const listRef = useRef<HTMLDivElement>(null);

  const show = (r: DirListing) => { setHere(r); setTyped(r.path); setSelected(null); setError(""); listRef.current?.scrollTo(0, 0); };
  const open = (path: string) => { api.listDirs(path).then(show).catch((e) => setError((e as Error).message)); };
  useEffect(() => {
    api.listDirs(start).catch(() => api.listDirs("")).then(show).catch((e) => setError((e as Error).message));
  }, [start]);

  const sep = here?.path.includes("\\") ? "\\" : "/";
  const join = (name: string) => (here!.path.endsWith("/") || here!.path.endsWith("\\") ? here!.path + name : here!.path + sep + name);
  const chosen = here ? (selected ? join(selected) : here.path) : "";
  const samePath = (a: string, b: string) => (sep === "\\" ? a.toLowerCase() === b.toLowerCase() : a === b);
  const inside = (root: string) => !!here && (samePath(here.path, root) || here.path.toLowerCase().startsWith(root.toLowerCase().replace(/[\\/]?$/, sep)));

  const onListKey = (e: KeyboardEvent) => {
    if (!here) return;
    const i = selected ? here.dirs.indexOf(selected) : -1;
    if (e.key === "ArrowDown") { e.preventDefault(); setSelected(here.dirs[Math.min(i + 1, here.dirs.length - 1)] ?? null); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setSelected(here.dirs[Math.max(i - 1, 0)] ?? null); }
    else if (e.key === "Enter" && selected) { e.preventDefault(); open(join(selected)); }
    else if (e.key === "Backspace" && here.parent) { e.preventDefault(); open(here.parent); }
  };
  useEffect(() => {
    if (selected) listRef.current?.querySelector(".folder-item.selected")?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  return (
    <Modal title="Choose a folder" onClose={onClose} className="folder-browser">
      <div className="folder-path">
        <button onClick={() => here?.parent && open(here.parent)} disabled={!here?.parent} title="Up one level">Up</button>
        <input aria-label="Folder path" value={typed} spellCheck={false} onChange={(e) => setTyped(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); open(typed); } }} />
        <button onClick={() => open(typed)}>Go</button>
      </div>
      <div className="folder-panes">
        <nav className="folder-places" aria-label="Places">
          {!!here?.places.length && <div className="folder-group">Places</div>}
          {here?.places.map((p) => (
            <button key={p.path} className={`folder-place ${samePath(here.path, p.path) ? "current" : ""}`} title={p.path} onClick={() => open(p.path)}>{p.name}</button>
          ))}
          {!!here?.drives.length && <div className="folder-group">{sep === "\\" ? "This PC" : "Computer"}</div>}
          {here?.drives.map((d) => (
            <button key={d.path} className={`folder-place ${inside(d.path) && d.path !== "/" ? "current" : ""}`} title={d.path} onClick={() => open(d.path)}>{d.name}</button>
          ))}
        </nav>
        <div className="folder-list" ref={listRef} role="listbox" aria-label="Folders" tabIndex={0} onKeyDown={onListKey}>
          {here?.dirs.map((d) => (
            <div key={d} role="option" aria-selected={selected === d} className={`folder-item ${selected === d ? "selected" : ""}`}
              onClick={() => setSelected(d)} onDoubleClick={() => open(join(d))}>{d}</div>
          ))}
          {here && !here.dirs.length && <p className="muted folder-empty">No subfolders.</p>}
        </div>
      </div>
      {error && <p className="err">{error}</p>}
      <div className="folder-foot">
        <span className="muted folder-chosen" title={chosen}>{chosen}</span>
        <div className="buttons">
          <button onClick={onClose}>Cancel</button>
          <button className="primary" disabled={!here} onClick={() => here && onPick(chosen)}>Use this folder</button>
        </div>
      </div>
    </Modal>
  );
}
