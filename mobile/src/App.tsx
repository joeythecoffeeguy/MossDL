import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { formatBytes, formatDuration, formatPercent, formatSpeed } from "../../src/lib/format";

interface Task {
  id: string;
  display_name: string | null;
  source_url: string;
  state: string;
  size: number | null;
  completed_bytes: number;
  speed_bytes_per_second: number;
  stage: string | null;
  error: string | null;
  paused_reason: string | null;
}

const RESTING = ["paused", "completed", "failed", "needs_user", "canceled"];
const title = (task: Task) => task.display_name || task.source_url;

const firstLink = (text: string) => text.match(/https?:\/\/\S+/)?.[0];

export default function App() {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [link, setLink] = useState("");
  const [message, setMessage] = useState("");
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Task | null>(null);
  const [format, setFormat] = useState("best");
  const [updating, setUpdating] = useState("");
  // Shared links use whatever format is chosen when they arrive.
  const chosen = useRef(format);
  chosen.current = format;

  const run = useCallback(async (command: string, args: Record<string, unknown>) => {
    setMessage("");
    try {
      await invoke(command, args);
      return true;
    } catch (error) {
      setMessage(String(error));
      return false;
    }
  }, []);

  const add = useCallback(
    async (url: string) => {
      setAdding(true);
      if (await run("add", { url, audioOnly: chosen.current === "audio", maxHeight: chosen.current === "audio" ? "best" : chosen.current })) setLink("");
      setAdding(false);
    },
    [run],
  );

  useEffect(() => {
    let stopped = false;
    let timer = 0;
    const poll = async () => {
      try {
        const shared = await invoke<string | null>("take_shared");
        const url = shared ? firstLink(shared) : undefined;
        if (url) {
          setLink(url);
          void add(url);
        }
        const next = await invoke<Task[]>("list");
        // The store lists oldest first.
        if (!stopped) setTasks(next.reverse());
      } catch (error) {
        if (!stopped) setMessage(String(error));
      }
      if (!stopped) timer = window.setTimeout(poll, 700);
    };
    void poll();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [add]);

  const update = async () => {
    setUpdating("Checking for a newer yt-dlp…");
    try {
      let status = await invoke<{ running: boolean; restart: boolean; error: string }>("update_engine", { start: true });
      while (status.running) {
        await new Promise((resolve) => window.setTimeout(resolve, 1000));
        status = await invoke("update_engine", { start: false });
      }
      setUpdating(status.error || (status.restart ? "Updated." : "Already up to date."));
    } catch (error) {
      setUpdating(String(error));
    }
  };

  return (
    <main>
      <h1>MossDL</h1>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const url = firstLink(link);
          if (url) void add(url);
          else setMessage("Paste a link that starts with http:// or https://");
        }}
      >
        <input
          type="text"
          inputMode="url"
          autoCapitalize="none"
          autoCorrect="off"
          placeholder="Paste a link"
          value={link}
          onChange={(event) => setLink(event.target.value)}
        />
        <button type="submit" disabled={adding || !link.trim()}>
          {adding ? "Adding…" : "Download"}
        </button>
        <select aria-label="Format for video sites" value={format} onChange={(event) => setFormat(event.target.value)}>
          <option value="best">Video, best quality</option>
          <option value="1080">Video, up to 1080p</option>
          <option value="720">Video, up to 720p</option>
          <option value="480">Video, up to 480p</option>
          <option value="audio">Audio only</option>
        </select>
      </form>
      {message && <p className="message" role="alert">{message}</p>}
      {tasks.length === 0 && <p className="empty">No downloads yet. Files are saved in Download/MossDL.</p>}
      <ul>
        {tasks.map((task) => (
          <Row key={task.id} task={task} run={run} onRemove={() => setRemoving(task)} />
        ))}
      </ul>
      <footer>
        <button onClick={() => void update()}>Update yt-dlp</button>
        {updating && <small>{updating}</small>}
      </footer>
      {removing && (
        <div className="sheet" role="dialog" aria-label="Remove download">
          <strong>{title(removing)}</strong>
          <button onClick={() => void run("remove", { id: removing.id, deleteFiles: false }).then(() => setRemoving(null))}>
            Remove from list
          </button>
          <button className="danger" onClick={() => void run("remove", { id: removing.id, deleteFiles: true }).then(() => setRemoving(null))}>
            Delete the file too
          </button>
          <button onClick={() => setRemoving(null)}>Cancel</button>
        </div>
      )}
    </main>
  );
}

function Row({ task, run, onRemove }: { task: Task; run: (c: string, a: Record<string, unknown>) => Promise<boolean>; onRemove: () => void }) {
  const active = !RESTING.includes(task.state);
  const speed = task.speed_bytes_per_second ?? 0;
  const percent = task.size ? formatPercent(task.completed_bytes, task.size) : 0;
  const word = task.state === "queued" ? "waiting" : task.state.replace(/_/g, " ");
  const status = word.charAt(0).toUpperCase() + word.slice(1);
  return (
    <li className={task.state}>
      <strong>{title(task)}</strong>
      <progress max={100} value={task.state === "completed" ? 100 : percent} />
      <small>
        {status} · {formatBytes(task.completed_bytes)}
        {task.size ? ` of ${formatBytes(task.size)}` : ""}
        {task.state === "downloading" && speed > 0 && ` · ${formatSpeed(speed)}`}
        {task.state === "downloading" && speed > 0 && task.size && ` · ${formatDuration((task.size - task.completed_bytes) / speed)} left`}
      </small>
      {task.paused_reason !== "Paused by user" && (task.error || task.paused_reason) && <small className="message">{task.error || task.paused_reason}</small>}
      <div>
        {task.state !== "completed" && (
          <button onClick={() => void run(active ? "pause" : "resume", { id: task.id })}>{active ? "Pause" : "Resume"}</button>
        )}
        <button onClick={onRemove}>Remove</button>
      </div>
    </li>
  );
}
