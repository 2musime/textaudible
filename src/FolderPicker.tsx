import { FolderIcon } from "./icons";

/** The last two parts of a path, so a deep folder still reads at a glance. */
export function shortPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  if (parts.length <= 2) return path;
  // Rejoin with the separator the path uses, so Windows shows backslashes.
  const sep = path.includes("\\") && !path.includes("/") ? "\\" : "/";
  return `…${sep}${parts.slice(-2).join(sep)}`;
}

/**
 * Where audio is saved, compactly: a folder button and the folder's name,
 * with the full path on hover. Used in Studio and on first run.
 */
export default function FolderPicker({
  path,
  onChoose,
  disabled = false,
}: {
  path: string | null;
  onChoose: () => void;
  disabled?: boolean;
}) {
  return (
    <div className="folder-picker">
      <button
        className="icon-button"
        onClick={onChoose}
        disabled={disabled}
        aria-label={path ? "Change folder" : "Choose folder"}
        title={path ? "Change folder" : "Choose folder"}
      >
        <FolderIcon />
      </button>
      {path ? (
        <span className="folder-path" title={path}>
          {shortPath(path)}
        </span>
      ) : (
        <button className="link" onClick={onChoose} disabled={disabled}>
          Choose a folder
        </button>
      )}
    </div>
  );
}
