/** A keyboard shortcut as separate key badges: Ctrl + Enter. */
export default function Keys({ keys }: { keys: string[] }) {
  return (
    <span className="keys" aria-label={keys.join(" + ")}>
      {keys.map((k, i) => (
        <span key={k} aria-hidden="true">
          {i > 0 && <span className="keys-plus">+</span>}
          <kbd>{k}</kbd>
        </span>
      ))}
    </span>
  );
}
