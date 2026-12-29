import { useCallback, useEffect, useRef, useState } from "react";
import { loadComments, type Comment } from "./api";

/**
 * The comments of a video. They load when this appears, and further ones only
 * when the end of the list comes into view.
 */
export default function Comments({ video, hidden }: { video: string; hidden: boolean }) {
  const list = useRef<HTMLElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const { comments, total, next, state, load } = usePages(video);

  // Only the first page loads on its own.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => load(), []);

  useEffect(() => {
    if (state !== "idle" || !next) return;
    const observer = new IntersectionObserver(
      (entries) => entries.some((entry) => entry.isIntersecting) && load(),
      { root: list.current, rootMargin: "400px" },
    );
    observer.observe(end.current!);
    return () => observer.disconnect();
  }, [state, next, load]);

  return (
    <aside className="comments" ref={list} hidden={hidden} tabIndex={0} aria-label="Comments">
      <h2>
        Comments
        {total && <span className="muted">{total}</span>}
      </h2>
      <CommentList video={video} comments={comments} />
      <div className="status" ref={end} aria-live="polite">
        {state === "loading" && <p className="muted">Loading comments…</p>}
        {state === "idle" && comments.length === 0 && !next && (
          <p className="muted">This video has no comments, or they are turned off.</p>
        )}
        {typeof state === "object" && <Failed message={state.error} onRetry={load} />}
      </div>
    </aside>
  );
}

const likes = (amount: string) => `${amount} ${amount === "1" ? "like" : "likes"}`;

function CommentList({ video, comments }: { video: string; comments: Comment[] }) {
  return (
    <ul>
      {comments.map((comment) => (
        <li key={comment.id}>
          <p className="meta">
            <strong className={comment.creator ? "creator" : undefined}>{comment.author || "Unnamed"}</strong>{" "}
            {[comment.age, comment.likes && likes(comment.likes)].filter(Boolean).join(" · ")}
          </p>
          <p className="body">{comment.text}</p>
          {comment.replies && (
            <Replies video={video} first={comment.replies} count={comment.replyCount} />
          )}
        </li>
      ))}
    </ul>
  );
}

/** Loaded when they are opened for the first time. */
function Replies({ video, first, count }: { video: string; first: string; count: string }) {
  const [open, setOpen] = useState(false);
  const { comments, next, state, load } = usePages(video, first);

  function toggle() {
    setOpen(!open);
    if (!open && comments.length === 0 && state !== "loading") load();
  }

  return (
    <>
      <button type="button" className="link" aria-expanded={open} onClick={toggle}>
        {open ? "Hide replies" : `Show replies${count && ` (${count})`}`}
      </button>
      {open && (
        <>
          <CommentList video={video} comments={comments} />
          <div className="status">
            {state === "loading" && <p className="muted">Loading replies…</p>}
            {state === "idle" && next && comments.length > 0 && (
              <button type="button" className="link" onClick={load}>
                Show more replies
              </button>
            )}
            {typeof state === "object" && <Failed message={state.error} onRetry={load} />}
          </div>
        </>
      )}
    </>
  );
}

function Failed({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <>
      <p className="error">{message}</p>
      <button type="button" className="quiet" onClick={onRetry}>
        Try again
      </button>
    </>
  );
}

type State = "idle" | "loading" | { error: string };

/** A list that grows by one page with every call of `load`. */
function usePages(video: string, first?: string) {
  const [comments, setComments] = useState<Comment[]>([]);
  const [total, setTotal] = useState<string | null>(null);
  const [next, setNext] = useState<string | null>(first ?? null);
  const [state, setState] = useState<State>(first ? "idle" : "loading");
  const busy = useRef(false);

  const load = useCallback(() => {
    if (busy.current) return;
    busy.current = true;
    setState("loading");
    loadComments(video, next ?? undefined)
      .then(
        (page) => {
          // Pages can overlap when somebody comments in the meantime.
          setComments((known) => {
            const ids = new Set(known.map((comment) => comment.id));
            return [...known, ...page.comments.filter((comment) => !ids.has(comment.id))];
          });
          setTotal((known) => known ?? page.total);
          // Without this, empty pages could load one after the other without end.
          setNext(page.comments.length > 0 ? page.next : null);
          setState("idle");
        },
        (error) => setState({ error: String(error) }),
      )
      .finally(() => (busy.current = false));
  }, [video, next]);

  return { comments, total, next, state, load };
}
