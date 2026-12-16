import { open } from "@tauri-apps/plugin-dialog";
import { ChevronDown, Disc3, FilePlus, FolderPlus, Plus } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { inputExtensions } from "../../ipc/files";
import { addFiles } from "./addFiles";

export async function pickFiles() {
  const extensions = await inputExtensions();
  const picked = await open({ multiple: true, filters: [{ name: "Audio", extensions }] });
  if (picked) await addFiles(Array.isArray(picked) ? picked : [picked]);
}

async function pickFolder() {
  const picked = await open({ directory: true });
  if (typeof picked === "string") await addFiles([picked]);
}

export async function pickCue() {
  const picked = await open({ multiple: true, filters: [{ name: "CUE", extensions: ["cue"] }] });
  if (picked) await addFiles(Array.isArray(picked) ? picked : [picked]);
}

/** "Open": files, a folder, or a CUE file whose album is split into tracks. */
export function OpenMenu() {
  const { t } = useTranslation();
  const [shown, setShown] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!shown) return;
    list.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const away = (e: MouseEvent) => {
      const target = e.target as Node;
      if (!list.current?.contains(target) && !button.current?.contains(target)) setShown(false);
    };
    document.addEventListener("mousedown", away);
    return () => document.removeEventListener("mousedown", away);
  }, [shown]);

  const close = () => {
    setShown(false);
    button.current?.focus();
  };
  const choose = (pick: () => Promise<void>) => () => {
    close();
    void pick();
  };

  return (
    <div className="open-wrap">
      <button
        ref={button}
        type="button"
        className="btn"
        aria-haspopup="menu"
        aria-expanded={shown}
        onClick={() => setShown(!shown)}
      >
        <Plus size={16} aria-hidden="true" />
        {t("Open")}
        <ChevronDown size={14} aria-hidden="true" />
      </button>
      {shown && (
        <div
          ref={list}
          className="menu open-menu"
          role="menu"
          aria-label={t("Open")}
          onKeyDown={(e) => {
            const items = [
              ...(list.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? []),
            ];
            const at = items.indexOf(document.activeElement as HTMLElement);
            if (e.key === "Escape" || e.key === "Tab") {
              e.preventDefault();
              close();
            } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const step = e.key === "ArrowDown" ? 1 : items.length - 1;
              items[(at + step) % items.length]?.focus();
            }
          }}
        >
          <button type="button" role="menuitem" onClick={choose(pickFiles)}>
            <FilePlus size={16} aria-hidden="true" />
            {t("Files …")}
          </button>
          <button type="button" role="menuitem" onClick={choose(pickFolder)}>
            <FolderPlus size={16} aria-hidden="true" />
            {t("Folder …")}
          </button>
          <button type="button" role="menuitem" onClick={choose(pickCue)}>
            <Disc3 size={16} aria-hidden="true" />
            <span>
              {t("CUE file …")}
              <small>{t("Split an album into tracks")}</small>
            </span>
          </button>
        </div>
      )}
    </div>
  );
}
