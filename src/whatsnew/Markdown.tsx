import { blocks, inline } from "./notes";

function Line({ text }: { text: string }) {
  return (
    <>
      {inline(text).map((s, i) =>
        // biome-ignore lint/suspicious/noArrayIndexKey: the runs of one line never move
        s.bold ? <strong key={i}>{s.text}</strong> : <span key={i}>{s.text}</span>,
      )}
    </>
  );
}

/** WHATS_NEW.md and CHANGELOG.md text as elements: no HTML from the file reaches the page.
 * `## ` headings become h2 (below the page's h1), `###` h3 and so on. */
export function Markdown({ md }: { md: string }) {
  return (
    <div className="md">
      {blocks(md).map((b, i) => {
        const key = `${i}-${b.kind}`;
        if (b.kind === "heading") {
          const level = Math.min(Math.max(b.level, 2), 4);
          const H = `h${level}` as "h2" | "h3" | "h4";
          return (
            <H key={key}>
              <Line text={b.text} />
            </H>
          );
        }
        if (b.kind === "list")
          return (
            <ul key={key}>
              {b.items.map((item, j) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: list items of a fixed text
                <li key={j}>
                  <Line text={item} />
                </li>
              ))}
            </ul>
          );
        return (
          <p key={key}>
            <Line text={b.text} />
          </p>
        );
      })}
    </div>
  );
}
