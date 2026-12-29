import { listen } from "@tauri-apps/api/event";
import { useEffect, useState, type FormEvent } from "react";
import {
  answerRequest,
  askToLead,
  leaveTogether,
  loadSession,
  startTogether,
  type Media,
  type Profile,
  type Session,
} from "./api";
import { ProfilePicture } from "./Profile";

const OFF: Session = {
  state: "off",
  code: "",
  you: 0,
  hosting: false,
  room: { members: [], leader: 0, requests: [], media: null },
  message: null,
};

/** The session of watching together, kept up to date. */
export function useSession(): Session {
  const [session, setSession] = useState(OFF);
  useEffect(() => {
    const listener = listen<Session>("together", ({ payload }) => setSession(payload));
    void listener.then(loadSession).then(setSession);
    return () => void listener.then((unlisten) => unlisten());
  }, []);
  return session;
}

/** "ABCDEFGHJ" as "ABC-DEF-GHJ", which is easier to read out. */
const formatCode = (code: string) => code.match(/.{1,3}/g)?.join("-") ?? "";

function Requests({ session }: { session: Session }) {
  const { you, room } = session;
  if (you !== room.leader) return null;
  const asking = room.members.filter((member) => room.requests.includes(member.id));
  return asking.map((member) => (
    <span className="inline" key={member.id}>
      <strong>{member.name} asks to lead</strong>
      <button type="button" onClick={() => void answerRequest(member.id, true)}>
        Accept
      </button>
      <button type="button" className="quiet" onClick={() => void answerRequest(member.id, false)}>
        Decline
      </button>
    </span>
  ));
}

function AskButton({ session }: { session: Session }) {
  const { you, room } = session;
  if (you === room.leader) return null;
  const asked = room.requests.includes(you);
  return (
    <button type="button" className="quiet" onClick={() => void askToLead(!asked)}>
      {asked ? "Asked, tap to cancel" : "Ask to lead"}
    </button>
  );
}

/** Below the video: who is there, who leads, and who would like to. */
export function SessionBar({ session }: { session: Session }) {
  const { you, room } = session;
  const leader = room.members.find((member) => member.id === room.leader);
  return (
    <div className="session-bar">
      <span className="faces" title={room.members.map((member) => member.name).join(", ")}>
        {room.members.map((member) => (
          <ProfilePicture key={member.id} profile={member} />
        ))}
      </span>
      <span className="muted">{you === room.leader ? "You lead" : `${leader?.name} leads`}</span>
      <Requests session={session} />
      <AskButton session={session} />
    </div>
  );
}

type Props = {
  session: Session;
  profile: Profile;
  onProfile: () => void;
  /** Whether it is about listening, in ChompyMusic. */
  music: boolean;
  onWatch: (media: Media) => void;
};

export function SessionPage({ session, profile, music, onProfile, onWatch }: Props) {
  const [code, setCode] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const { room, state } = session;

  function begin(code?: string) {
    setError(null);
    startTogether(profile, code).catch((error) => setError(String(error)));
  }
  function join(event: FormEvent) {
    event.preventDefault();
    begin(code);
  }

  const message = error ?? session.message;
  return (
    <section className="narrow settings">
      <h1>{music ? "Listen together" : "Watch together"}</h1>
      {message && <p className="error">{message}</p>}

      {state === "off" && (
        <>
          <div className="card">
            <h2>Start a session</h2>
            <p className="muted">
              You get a code for up to four friends. You choose the {music ? "songs" : "video"}, and{" "}
              {music ? "they play" : "it plays"} at the same time for everyone.
            </p>
            <button type="button" onClick={() => begin()}>
              Get a code
            </button>
          </div>
          <form className="card" onSubmit={join}>
            <h2>Join a session</h2>
            <div className="inline">
              <input
                type="text"
                className="code-input"
                aria-label="Code"
                placeholder="ABC-DEF-GHJ"
                value={code}
                onChange={(event) => setCode(event.target.value)}
                maxLength={16}
                autoComplete="off"
                spellCheck={false}
              />
              <button type="submit" disabled={code.replace(/[\s-]/g, "").length !== 9}>
                Join
              </button>
            </div>
          </form>
          <p className="muted">
            {profile.name.trim()
              ? `Others see you as ${profile.name.trim()}. `
              : "You have no name yet. "}
            <button type="button" className="link" onClick={onProfile}>
              Edit profile
            </button>
          </p>
          <p className="muted">
            Your computers connect directly and encrypted, so the others could find out your IP
            address. Only share the code with people you trust.
          </p>
        </>
      )}

      {(state === "connecting" || state === "reconnecting") && (
        <div className="card">
          <p aria-live="polite">
            {state === "connecting" ? "Connecting…" : "The connection was lost. Trying again…"}
          </p>
          <button type="button" className="quiet" onClick={() => void leaveTogether()}>
            Cancel
          </button>
        </div>
      )}

      {state === "open" && (
        <>
          <div className="card">
            <h2>Code</h2>
            <span className="code">{formatCode(session.code)}</span>
            <div className="inline">
              <button
                type="button"
                onClick={async () => {
                  await navigator.clipboard.writeText(formatCode(session.code));
                  setCopied(true);
                  window.setTimeout(() => setCopied(false), 2000);
                }}
              >
                {copied ? "Copied" : "Copy code"}
              </button>
              <button type="button" className="quiet" onClick={() => void leaveTogether()}>
                {session.hosting ? "End session" : "Leave"}
              </button>
            </div>
            <p className="muted">
              Your friends open Watch together or Listen together and enter this code. It works for
              videos and songs until the session ends.
            </p>
          </div>
          <div className="card">
            <h2>{room.members.length} of 5 people</h2>
            <ul className="people">
              {room.members.map((member) => (
                <li key={member.id}>
                  <ProfilePicture profile={member} />
                  <span className="label">
                    {member.name}
                    {member.id === session.you && " (you)"}
                    {member.id === room.leader && <small>Leads and chooses what plays</small>}
                  </span>
                  {member.id === session.you && <AskButton session={session} />}
                </li>
              ))}
            </ul>
            <Requests session={session} />
          </div>
          {room.media ? (
            <div className="card">
              <h2>Now playing</h2>
              <p>{room.media.title || (room.media.music ? "A song" : "A video")}</p>
              <button type="button" onClick={() => onWatch(room.media!)}>
                {room.media.music ? "Listen" : "Watch"}
              </button>
            </div>
          ) : (
            <p className="muted">
              {session.you === room.leader
                ? "Open any video or song, also your own under Downloads, and it starts for everyone."
                : "As soon as the leader opens a video or song, it starts here."}
            </p>
          )}
        </>
      )}
    </section>
  );
}
