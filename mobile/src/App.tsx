import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { formatBytes, formatDuration, formatPercent, formatSpeed } from "../../src/lib/format";

interface Task {
  id: string;
  display_name: string;
  state: string;
  size: number | null;
  completed_bytes: number;
  speed?: number;
  speed_bps?: number;
  error: string | null;
  paused_reason: string | null;
  waiting: boolean;
}

const firstLink = (text: string) => text.match(/https?:\/\/\S+/)?.[0];

export default function App() {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [link, setLink] = useState("");
  const [message, setMessage] = useState("");
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Task | null>(null);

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
      if (await run("add", { url })) setLink("");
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
          placeholder="Paste a direct file link"
          value={link}
          onChange={(event) => setLink(event.target.value)}
        />
        <button type="submit" disabled={adding || !link.trim()}>
          {adding ? "Checking…" : "Download"}
        </button>
      </form>
      {message && <p className="message" role="alert">{message}</p>}
      {tasks.length === 0 && <p className="empty">No downloads yet. Files are saved in Download/MossDL.</p>}
      <ul>
        {tasks.map((task) => (
          <Row key={task.id} task={task} run={run} onRemove={() => setRemoving(task)} />
        ))}
      </ul>
      {removing && (
        <div className="sheet" role="dialog" aria-label="Remove download">
          <strong>{removing.display_name}</strong>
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
  const active = task.state === "downloading" || task.waiting;
  const speed = task.speed_bps ?? task.speed ?? 0;
  const percent = task.size ? formatPercent(task.completed_bytes, task.size) : 0;
  const status = task.waiting ? "Waiting" : task.state.charAt(0).toUpperCase() + task.state.slice(1);
  return (
    <li className={task.state}>
      <strong>{task.display_name}</strong>
      <progress max={100} value={task.state === "completed" ? 100 : percent} />
      <small>
        {status} · {formatBytes(task.completed_bytes)}
        {task.size ? ` of ${formatBytes(task.size)}` : ""}
        {task.state === "downloading" && speed > 0 && ` · ${formatSpeed(speed)}`}
        {task.state === "downloading" && speed > 0 && task.size && ` · ${formatDuration((task.size - task.completed_bytes) / speed)} left`}
      </small>
      {(task.error || task.paused_reason) && <small className="message">{task.error || task.paused_reason}</small>}
      <div>
        {task.state !== "completed" && (
          <button onClick={() => void run(active ? "pause" : "resume", { id: task.id })}>{active ? "Pause" : "Resume"}</button>
        )}
        <button onClick={onRemove}>Remove</button>
      </div>
    </li>
  );
}
