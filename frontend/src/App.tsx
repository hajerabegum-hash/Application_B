import { useCallback, useEffect, useMemo, useState } from "react";
import { NavLink, Navigate, Route, Routes, useLocation } from "react-router-dom";
import {
  AlertCircle, ArrowRight, Bell, BookOpenCheck, Check, ChevronDown, CircleHelp, ClipboardList,
  DoorOpen, LayoutDashboard, LogOut, Map, Menu, Plus, Search, Settings2, Users,
} from "lucide-react";
import { api, requests } from "./api";
import type { ClassroomTable, DashboardStats, FloorPlan, Room, Seat, Subtask, Task, User } from "./types";

const columns: { id: Task["status"]; label: string; tone: string }[] = [
  { id: "todo", label: "To do", tone: "todo" },
  { id: "in_progress", label: "In progress", tone: "progress" },
  { id: "done", label: "Done", tone: "done" },
];

function App() {
  const [user, setUser] = useState<User | null>(null);
  const [booting, setBooting] = useState(true);
  const [error, setError] = useState("");
  const location = useLocation();

  useEffect(() => {
    requests.me().then(({ data }) => setUser(data)).catch(() => setUser(null)).finally(() => setBooting(false));
  }, []);
  const login = async (username: string, password: string) => {
    try {
      const { data } = await requests.login(username, password);
      setUser(data.user);
      setError("");
    } catch (requestError) {
      const status = (requestError as { response?: { status?: number } }).response?.status;
      setError(status === 429
        ? "Too many sign-in attempts. Please wait a minute and try again."
        : "Sign in failed. Check your username and password.");
    }
  };
  const logout = async () => {
    try {
      await requests.logout();
    } catch {
      setError("Sign out could not invalidate your session on the server.");
    } finally {
      setUser(null);
    }
  };
  if (booting) return <div className="loading-screen">Loading your workspace…</div>;
  if (!user) return <Login onLogin={login} error={error} />;

  const nav = [
    { to: "/", label: "Dashboard", icon: LayoutDashboard },
    { to: "/rooms", label: "Rooms", icon: DoorOpen, admin: true },
    { to: "/tables", label: "Tables & seats", icon: Users, admin: true },
    { to: "/tasks", label: "Tasks", icon: ClipboardList },
    { to: "/kanban", label: "Kanban board", icon: BookOpenCheck },
    { to: "/floor-plan", label: "Floor plan", icon: Map },
    { to: "/users", label: "Users", icon: Users, admin: true },
    { to: "/account", label: "Account security", icon: Settings2 },
  ].filter((item) => !item.admin || user.role === "admin");

  return <div className="app-shell">
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark"><BookOpenCheck size={19} /></div><div><strong>Classroom</strong><small>WORKSPACE</small></div></div>
      <div className="workspace-label">WORKSPACE</div>
      <nav className="side-nav">{nav.map(({ to, label, icon: Icon }) =>
        <NavLink key={to} to={to} end={to === "/"} className={({ isActive }) => `nav-item ${isActive ? "active" : ""}`}>
          <Icon size={18} strokeWidth={1.8} /><span>{label}</span>{label === "Tasks" && <span className="nav-dot" />}
        </NavLink>)}</nav>
      <div className="sidebar-bottom">
        <div className="account-card"><div className="avatar">{user.username.slice(0, 1).toUpperCase()}</div><div className="account-info"><b>{user.username}</b><small>{user.role === "admin" ? "Administrator" : "Student"}</small></div><button aria-label="Log out" className="icon-btn" onClick={logout}><LogOut size={17} /></button></div>
      </div>
    </aside>
    <main className="main-area">
      <header className="topbar"><button className="mobile-menu icon-btn" aria-label="Menu"><Menu size={19} /></button><div className="breadcrumb">Workspace <span>/</span> <b>{nav.find(n => n.to === location.pathname)?.label ?? "Dashboard"}</b></div><div className="top-actions"><div className="searchbox"><Search size={16} /><input placeholder="Search anything..." aria-label="Search" /></div><button className="icon-btn notification" aria-label="Notifications"><Bell size={18} /><i /></button><div className="top-avatar">{user.username[0].toUpperCase()}</div></div></header>
      <div className="page-content">
        <Routes>
          <Route path="/" element={<Dashboard user={user} />} />
          <Route path="/rooms" element={<Rooms />} />
          <Route path="/tables" element={<TablesAndSeats />} />
          <Route path="/tasks" element={<TasksPage user={user} />} />
          <Route path="/kanban" element={<Kanban user={user} />} />
          <Route path="/floor-plan" element={<FloorPlanPage />} />
          <Route path="/users" element={<UsersPage />} />
          <Route path="/account" element={<AccountPage onPasswordChanged={() => { setError("Password changed. Sign in with your new password."); setUser(null); }} />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </div>
      <footer className="footer">Classroom Manager <span>·</span> Keep your projects moving forward <button aria-label="Help"><CircleHelp size={15} /></button></footer>
    </main>
  </div>;
}

function Login({ onLogin, error }: { onLogin: (username: string, password: string) => void; error: string }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  return <div className="login-page"><div className="login-card">
    <div className="brand login-brand"><div className="brand-mark"><BookOpenCheck size={19} /></div><div><strong>Classroom</strong><small>PROJECT WORKSPACE</small></div></div>
    <div className="login-heading"><span className="eyebrow">WELCOME BACK</span><h1>Sign in to your workspace</h1><p>Manage your classroom tasks and team progress.</p></div>
    <form onSubmit={(event) => { event.preventDefault(); onLogin(username, password); }}>
      <label>Username<input value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="username" required /></label>
      <label>Password<input type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" required /></label>
      {error && <div className="error-message"><AlertCircle size={16} />{error}</div>}
      <button className="button primary full" type="submit">Sign in <ArrowRight size={17} /></button>
    </form>
  </div></div>;
}

function PageTitle({ eyebrow, title, description, children }: { eyebrow?: string; title: string; description?: string; children?: React.ReactNode }) {
  return <div className="page-title"><div>{eyebrow && <span className="eyebrow">{eyebrow}</span>}<h1>{title}</h1>{description && <p>{description}</p>}</div>{children && <div className="title-actions">{children}</div>}</div>;
}

function useWorkspace() {
  const [rooms, setRooms] = useState<Room[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const [roomResponse, taskResponse] = await Promise.all([requests.rooms(), requests.tasks()]);
      setRooms(roomResponse.data); setTasks(taskResponse.data); setError("");
    } catch { setError("Could not load workspace data. Check that the Rust API is running."); }
    finally { setLoading(false); }
  }, []);
  useEffect(() => { void refresh(); }, [refresh]);
  return { rooms, tasks, loading, error, refresh, setTasks };
}

function Dashboard({ user }: { user: User }) {
  const { rooms, tasks, loading, error } = useWorkspace();
  const [stats, setStats] = useState<DashboardStats | null>(null);
  useEffect(() => { requests.stats().then(({ data }) => setStats(data)).catch(() => undefined); }, []);
  const counts = [
    { label: "Total rooms", value: stats?.rooms ?? rooms.length, className: "violet", icon: DoorOpen },
    { label: "Total tables", value: stats?.tables ?? "—", className: "blue", icon: Users },
    { label: "Total seats", value: stats?.seats ?? "—", className: "orange", icon: Users },
    { label: "Total tasks", value: stats?.tasks ?? tasks.length, className: "green", icon: ClipboardList },
    { label: "Completed", value: stats?.completed_tasks ?? tasks.filter(task => task.status === "done").length, className: "green", icon: Check },
    { label: "Pending", value: stats?.pending_tasks ?? tasks.filter(task => task.status === "todo").length, className: "orange", icon: ClipboardList },
  ];
  const completed = stats?.completed_tasks ?? tasks.filter(task => task.status === "done").length;
  const pending = stats?.pending_tasks ?? tasks.filter(task => task.status === "todo").length;
  return <>
    <PageTitle eyebrow="OVERVIEW" title={`Good ${getGreeting()}, ${user.username}`} description="Here's what's happening in your classroom today.">
      <button className="button secondary"><ChevronDown size={16} /> This week</button>
    </PageTitle>
    {error && <Notice message={error} />}
    <div className="stat-grid">{counts.map(({ label, value, className, icon: Icon }) => <div className="stat-card" key={label}>
      <div className="stat-top"><span>{label}</span><div className={`stat-icon ${className}`}><Icon size={18} /></div></div><strong>{loading ? "…" : value}</strong><small><span className="growth">↗</span> Workspace overview</small>
    </div>)}</div>
    <div className="overview-grid">
      <section className="panel activity-panel"><div className="panel-heading"><div><h2>Task activity</h2><p>Progress across your assigned work</p></div><button className="text-button">This week <ChevronDown size={14} /></button></div>
        <div className="chart-area"><div className="chart-y"><span>100%</span><span>75%</span><span>50%</span><span>25%</span><span>0%</span></div><div className="chart-lines"><div className="chart-line" /><div className="chart-line" /><div className="chart-line" /><div className="chart-line" /><div className="chart-bars">{[38, 55, 42, 69, 50, 82, 61, 76, 48, 91, 67, 78].map((height, i) => <div className="bar-group" key={i}><i style={{ height: `${height}%` }} /><i className="bar-light" style={{ height: `${Math.max(14, height - 23)}%` }} /></div>)}</div><div className="chart-x"><span>Mon</span><span>Tue</span><span>Wed</span><span>Thu</span><span>Fri</span><span>Sat</span><span>Sun</span></div></div></div>
        <div className="chart-legend"><span><i className="legend-dot primary-dot" />Tasks completed</span><span><i className="legend-dot light-dot" />Tasks created</span></div>
      </section>
      <section className="panel progress-panel"><div className="panel-heading"><div><h2>Task status</h2><p>Overview of your task progress</p></div><button className="icon-btn" aria-label="More options">···</button></div>
        <div className="donut-wrap"><div className="donut" style={{ "--done": `${tasks.length ? completed / tasks.length * 100 : 0}%` } as React.CSSProperties}><div><strong>{tasks.length ? Math.round(completed / tasks.length * 100) : 0}%</strong><small>Completed</small></div></div></div>
        <div className="status-legend"><div><span><i className="legend-dot primary-dot" />Completed</span><b>{completed}</b></div><div><span><i className="legend-dot orange-dot" />In progress</span><b>{tasks.filter(t => t.status === "in_progress").length}</b></div><div><span><i className="legend-dot pale-dot" />To do</span><b>{pending}</b></div></div>
      </section>
    </div>
    <div className="panel task-table-panel"><div className="panel-heading"><div><h2>Recent tasks</h2><p>Your latest classroom assignments</p></div><a className="text-button" href="/tasks">View all <ArrowRight size={15} /></a></div>
      {loading ? <Loading /> : <TaskTable tasks={tasks.slice(0, 5)} />}
    </div>
  </>;
}

function getGreeting() { const hour = new Date().getHours(); return hour < 12 ? "morning" : hour < 17 ? "afternoon" : "evening"; }
function Loading() { return <div className="loading-inline"><span className="spinner" />Loading…</div>; }
function Notice({ message }: { message: string }) { return <div className="notice"><AlertCircle size={17} />{message}</div>; }

function StatusBadge({ status }: { status: Task["status"] }) {
  const label = status === "todo" ? "To do" : status === "in_progress" ? "In progress" : "Done";
  return <span className={`status-badge ${status}`}><i />{label}</span>;
}

function TaskTable({ tasks }: { tasks: Task[] }) {
  if (!tasks.length) return <div className="empty-state">No tasks yet. Create a task to get started.</div>;
  return <div className="table-scroll"><table><thead><tr><th>TASK NAME</th><th>ASSIGNMENT</th><th>SUBTASKS</th><th>STATUS</th></tr></thead>
    <tbody>{tasks.map(task => <tr key={task.id}><td><div className="task-name-cell"><span className="task-check">{task.status === "done" && <Check size={13} />}</span><div><b>{task.title}</b><small>{task.description || "No description provided"}</small></div></div></td><td><span className="assignment-type">{task.assignment_type === "group" ? "Group" : "Individual"}</span><span className="assignment-name">{task.assignment_name}</span></td><td><span className="subtask-counter">{task.completed_subtasks}/{task.total_subtasks}</span></td><td><StatusBadge status={task.status} /></td></tr>)}</tbody></table></div>;
}

function Rooms() {
  const { rooms, loading, error, refresh } = useWorkspace();
  const [name, setName] = useState(""); const [description, setDescription] = useState(""); const [saving, setSaving] = useState(false); const [message, setMessage] = useState("");
  const add = async (event: React.FormEvent) => { event.preventDefault(); setSaving(true); setMessage(""); try { await requests.createRoom(name, description); setName(""); setDescription(""); await refresh(); } catch { setMessage("Unable to create room. Room names must be unique."); } finally { setSaving(false); } };
  return <><PageTitle eyebrow="ORGANIZATION" title="Rooms" description="Create and organize your classroom spaces." /><div className="management-grid"><section className="panel"><div className="panel-heading"><div><h2>All rooms</h2><p>{rooms.length} classroom spaces</p></div></div>{error ? <Notice message={error} /> : loading ? <Loading /> : rooms.length ? rooms.map(room => <div className="room-row" key={room.id}><div className="room-icon"><DoorOpen size={19} /></div><div><b>{room.name}</b><small>{room.description || "No description"}</small></div><span className="room-created">{new Date(room.created_at).toLocaleDateString()}</span></div>) : <div className="empty-state">No rooms have been created yet.</div>}</section>
    <section className="panel form-panel"><h2>Create a room</h2><p>Add a space for your tables, seats, and tasks.</p><form onSubmit={add}><label>Room name<input placeholder="e.g. Room A" value={name} onChange={e => setName(e.target.value)} required /></label><label>Description<textarea placeholder="What is this room used for?" value={description} onChange={e => setDescription(e.target.value)} rows={3} /></label>{message && <Notice message={message} />}<button className="button primary full" disabled={saving}>{saving ? "Creating…" : <><Plus size={16} /> Create room</>}</button></form></section></div></>;
}

function TablesAndSeats() {
  const { rooms } = useWorkspace(); const [roomId, setRoomId] = useState(""); const [tables, setTables] = useState<ClassroomTable[]>([]); const [seats, setSeats] = useState<Record<string, Seat[]>>({}); const [users, setUsers] = useState<User[]>([]); const [tableName, setTableName] = useState(""); const [seatNames, setSeatNames] = useState<Record<string, string>>({}); const [message, setMessage] = useState("");
  useEffect(() => { if (!roomId && rooms[0]) setRoomId(rooms[0].id); }, [rooms, roomId]);
  const refresh = useCallback(async () => { if (!roomId) return; try { const [{ data }, userData] = await Promise.all([requests.tables(roomId), requests.users()]); setTables(data); setUsers(userData.data); const rows = await Promise.all(data.map(async table => [table.id, (await requests.seats(table.id)).data] as const)); setSeats(Object.fromEntries(rows)); } catch { setMessage("Could not load tables and seats."); } }, [roomId]);
  useEffect(() => { void refresh(); }, [refresh]);
  const addTable = async (e: React.FormEvent) => { e.preventDefault(); try { await requests.createTable(roomId, tableName); setTableName(""); await refresh(); } catch { setMessage("Unable to create table. Check the name and room."); } };
  const addSeat = async (e: React.FormEvent, tableId: string) => { e.preventDefault(); const name = seatNames[tableId]; if (!name) return; try { await requests.createSeat(tableId, name); setSeatNames({ ...seatNames, [tableId]: "" }); await refresh(); } catch { setMessage("Unable to create seat. Seat names must be unique within a table."); } };
  const assign = async (seat: Seat, userId: string) => { try { await requests.updateSeat(seat.id, seat.name, userId || null); await refresh(); } catch { setMessage("Unable to assign this user to the seat."); } };
  return <><PageTitle eyebrow="ORGANIZATION" title="Tables & seats" description="Arrange tables and assign students to seats." /><div className="toolbar"><label className="select-label">Room<select value={roomId} onChange={e => setRoomId(e.target.value)}>{rooms.map(room => <option value={room.id} key={room.id}>{room.name}</option>)}</select></label><form className="inline-form" onSubmit={addTable}><input placeholder="New table name" value={tableName} onChange={e => setTableName(e.target.value)} required disabled={!roomId} /><button className="button primary" disabled={!roomId}><Plus size={15} /> Add table</button></form></div>{message && <Notice message={message} />}
    <div className="seat-table-grid">{tables.map(table => <section className="panel table-panel" key={table.id}><div className="panel-heading"><div><span className="table-symbol"><Users size={16} /></span><h2>{table.name}</h2><p>{seats[table.id]?.length ?? 0} seats</p></div><span className="mini-pill">{rooms.find(r => r.id === roomId)?.name}</span></div><div className="seat-list">{(seats[table.id] ?? []).map(seat => <div className="seat-row" key={seat.id}><div className="seat-avatar">{seat.name.slice(-1)}</div><b>{seat.name}</b><select aria-label={`Assign user to ${seat.name}`} value={seat.user_id ?? ""} onChange={e => void assign(seat, e.target.value)}><option value="">Unassigned</option>{users.filter(u => u.role === "user").map(u => <option key={u.id} value={u.id}>{u.username}</option>)}</select></div>)}</div><form className="add-seat-form" onSubmit={e => void addSeat(e, table.id)}><input placeholder="Seat name" value={seatNames[table.id] ?? ""} onChange={e => setSeatNames({ ...seatNames, [table.id]: e.target.value })} required /><button className="button subtle" aria-label={`Add seat to ${table.name}`}><Plus size={16} /> Seat</button></form></section>)}</div>{!tables.length && <div className="panel empty-state">Create a table in this room to start assigning seats.</div>}</>;
}

function useTaskActions(initial: Task[]) {
  const [tasks, setTasks] = useState(initial);
  useEffect(() => setTasks(initial), [initial]);
  const move = async (task: Task, status: Task["status"]) => {
    const { data } = await requests.updateStatus(task.id, status);
    setTasks(current => current.map(item => item.id === task.id ? data : item));
  };
  return { tasks, move, setTasks };
}

function Kanban({ user }: { user: User }) {
  const { tasks: initial, loading, error, refresh } = useWorkspace(); const { tasks, move } = useTaskActions(initial);
  const onMove = async (task: Task, status: Task["status"]) => { try { await move(task, status); } catch { window.alert("Task update failed. Refresh to see the latest saved status."); await refresh(); } };
  return <><PageTitle eyebrow="TASK MANAGEMENT" title="Kanban board" description="Track project work from start to completion."><button className="button secondary"><ChevronDown size={16} /> All tasks</button></PageTitle>{error && <Notice message={error} />}{loading && <Loading />}
    <div className="kanban-board">{columns.map(column => { const items = tasks.filter(task => task.status === column.id); return <section className="kanban-column" key={column.id}><div className="column-heading"><div><i className={`column-dot ${column.tone}`} /><h2>{column.label}</h2><span className="column-count">{items.length}</span></div><button className="icon-btn" aria-label={`More ${column.label} options`}>···</button></div><div className="kanban-cards">{items.map(task => <TaskCard key={task.id} task={task} canEdit={user.role === "admin"} move={onMove} onRefresh={refresh} />)}{!items.length && <div className="column-empty">No tasks here yet</div>}</div></section>; })}</div>
  </>;
}

function TaskCard({ task, canEdit, move, onRefresh }: { task: Task; canEdit: boolean; move: (task: Task, status: Task["status"]) => void; onRefresh: () => void }) {
  const [subtasks, setSubtasks] = useState<Subtask[] | null>(null); const [expanded, setExpanded] = useState(false); const [newSubtask, setNewSubtask] = useState(""); const [busy, setBusy] = useState(false);
  const loadSubtasks = async () => { if (!subtasks) setSubtasks((await requests.subtasks(task.id)).data); setExpanded(!expanded); };
  const complete = async (subtask: Subtask) => { setBusy(true); try { const { data } = await requests.completeSubtask(subtask.id); setSubtasks(current => current?.map(row => row.id === data.id ? data : row) ?? []); onRefresh(); } catch { window.alert("Could not save subtask completion."); } finally { setBusy(false); } };
  const add = async (event: React.FormEvent) => { event.preventDefault(); if (!newSubtask.trim()) return; setBusy(true); try { const { data } = await requests.createSubtask(task.id, newSubtask); setSubtasks(current => [...(current ?? []), data]); setNewSubtask(""); onRefresh(); } catch { window.alert("Could not create subtask. Only administrators can add subtasks."); } finally { setBusy(false); } };
  const progress = task.total_subtasks ? Math.round(task.completed_subtasks / task.total_subtasks * 100) : 0;
  return <article className="task-card"><div className="card-overline"><span className={`assignment-chip ${task.assignment_type}`}>{task.assignment_type === "group" ? <Users size={12} /> : <BookOpenCheck size={12} />}{task.assignment_type}</span><button className="icon-btn card-more" aria-label="Task options">···</button></div><h3>{task.title}</h3><p className="task-description">{task.description || "No description provided."}</p><div className="card-assignment"><span className="assignee-avatar">{task.assignment_name.slice(0, 1)}</span><span>{task.assignment_name}</span></div><button className="progress-toggle" onClick={() => void loadSubtasks()} aria-expanded={expanded}><span>Subtasks <b>{task.completed_subtasks}/{task.total_subtasks}</b></span><b>{progress}%</b></button><div className="progress-track"><i style={{ width: `${progress}%` }} /></div>
    {expanded && <div className="subtask-list">{subtasks?.map(subtask => <label key={subtask.id} className={`subtask-item ${subtask.completed ? "complete" : ""}`}><input type="checkbox" checked={subtask.completed} disabled={subtask.completed || busy} onChange={() => void complete(subtask)} /><span>{subtask.title}</span></label>)}{canEdit && <form className="add-subtask" onSubmit={add}><input aria-label="New subtask" placeholder="Add a subtask…" value={newSubtask} onChange={e => setNewSubtask(e.target.value)} /><button aria-label="Create subtask" disabled={busy}><Plus size={14} /></button></form>}</div>}
    <div className="card-bottom"><StatusBadge status={task.status} /><label className="move-select"><span className="sr-only">Move {task.title} to status</span><select value={task.status} onChange={e => void move(task, e.target.value as Task["status"])} aria-label={`Update status for ${task.title}`}><option value="todo">Move to To do</option><option value="in_progress">Move to In progress</option><option value="done">Move to Done</option></select><ChevronDown size={13} /></label></div>
  </article>;
}

function TasksPage({ user }: { user: User }) {
  const { rooms, tasks, loading, error, refresh } = useWorkspace(); const [roomId, setRoomId] = useState(""); const [tables, setTables] = useState<ClassroomTable[]>([]); const [seats, setSeats] = useState<Seat[]>([]); const [assignment, setAssignment] = useState<"group" | "individual">("group"); const [title, setTitle] = useState(""); const [description, setDescription] = useState(""); const [target, setTarget] = useState(""); const [message, setMessage] = useState("");
  useEffect(() => { if (!roomId && rooms[0]) setRoomId(rooms[0].id); }, [rooms, roomId]);
  useEffect(() => { if (!roomId) return; requests.tables(roomId).then(async response => { setTables(response.data); const all = await Promise.all(response.data.map(table => requests.seats(table.id))); setSeats(all.flatMap(row => row.data)); }).catch(() => setMessage("Could not load assignment targets.")); }, [roomId]);
  const create = async (e: React.FormEvent) => { e.preventDefault(); setMessage(""); try { await requests.createTask({ title, description, room_id: roomId, assignment_type: assignment, table_id: assignment === "group" ? target : null, seat_id: assignment === "individual" ? target : null }); setTitle(""); setDescription(""); setTarget(""); await refresh(); } catch { setMessage("Unable to create task. Check the selected room and assignment."); } };
  return <><PageTitle eyebrow="TASK MANAGEMENT" title="Tasks" description="Manage assignments and monitor project progress." />{error && <Notice message={error} />}{message && <Notice message={message} />}
    {user.role === "admin" && <section className="panel create-task-panel"><div className="panel-heading"><div><h2>Create a task</h2><p>Assign a group project to a table or individual work to a seat.</p></div></div><form className="task-create-form" onSubmit={create}><label>Task title<input value={title} onChange={e => setTitle(e.target.value)} placeholder="e.g. Prepare project presentation" required /></label><label>Description<input value={description} onChange={e => setDescription(e.target.value)} placeholder="Add a few details" /></label><label>Room<select value={roomId} onChange={e => setRoomId(e.target.value)} required>{rooms.map(r => <option key={r.id} value={r.id}>{r.name}</option>)}</select></label><label>Assignment<select value={assignment} onChange={e => { setAssignment(e.target.value as "group" | "individual"); setTarget(""); }}><option value="group">Group — table</option><option value="individual">Individual — seat</option></select></label><label>{assignment === "group" ? "Table" : "Seat"}<select value={target} onChange={e => setTarget(e.target.value)} required><option value="">Choose…</option>{assignment === "group" ? tables.map(t => <option key={t.id} value={t.id}>{t.name}</option>) : seats.map(s => <option key={s.id} value={s.id}>{s.name} {s.username ? `(${s.username})` : "(unassigned)"}</option>)}</select></label><button className="button primary" disabled={!roomId}><Plus size={16} /> Create task</button></form></section>}
    <div className="panel task-table-panel"><div className="panel-heading"><div><h2>All tasks</h2><p>{tasks.length} assignments</p></div></div>{loading ? <Loading /> : <TaskTable tasks={tasks} />}</div>
  </>;
}

function FloorPlanPage() {
  const { rooms } = useWorkspace(); const [roomId, setRoomId] = useState(""); const [plan, setPlan] = useState<FloorPlan | null>(null); const [selected, setSelected] = useState<{ type: "table" | "seat"; id: string; name: string } | null>(null); const [error, setError] = useState("");
  useEffect(() => { if (!roomId && rooms[0]) setRoomId(rooms[0].id); }, [rooms, roomId]);
  const refresh = useCallback(async () => { if (!roomId) return; try { const { data } = await requests.floorPlan(roomId); setPlan(data); setError(""); } catch { setError("Could not load the persisted floor plan."); } }, [roomId]);
  useEffect(() => { void refresh(); }, [refresh]);
  const selectedTasks = useMemo(() => { if (!selected || !plan) return []; const table = plan.tables.find(t => t.id === selected.id); if (selected.type === "table") return table?.tasks ?? []; return plan.tables.flatMap(t => t.seats.find(s => s.id === selected.id)?.tasks ?? []); }, [selected, plan]);
  return <><PageTitle eyebrow="CLASSROOM LAYOUT" title="Floor plan" description="Select a table or seat to see the tasks assigned there."><label className="select-label">Room<select value={roomId} onChange={e => { setRoomId(e.target.value); setSelected(null); }}>{rooms.map(room => <option key={room.id} value={room.id}>{room.name}</option>)}</select></label></PageTitle>{error && <Notice message={error} />}
    <div className="floor-plan-layout"><section className="floor-room"><div className="floor-heading"><div><span className="eyebrow">CLASSROOM LAYOUT</span><h2>{plan?.room.name ?? "Select a room"}</h2></div><div className="floor-legend"><span><i className="legend-dot pale-dot" />To do</span><span><i className="legend-dot orange-dot" />In progress</span><span><i className="legend-dot primary-dot" />Done</span></div></div>{!plan?.tables.length ? <div className="floor-empty">Add tables and seats to visualize your room.</div> : <div className="floor-grid">{plan.tables.map(table => <div className={`floor-table ${selected?.id === table.id ? "selected" : ""}`} key={table.id}><button className="table-head" onClick={() => setSelected({ type: "table", id: table.id, name: table.name })}><span className="table-label"><Users size={15} />{table.name}</span><span className="task-count">{table.tasks.length} tasks</span></button><div className="seat-grid">{table.seats.map(seat => <button key={seat.id} className={`floor-seat ${selected?.id === seat.id ? "selected" : ""}`} onClick={() => setSelected({ type: "seat", id: seat.id, name: seat.name })}><span className="seat-name">{seat.name}</span><small>{seat.username ?? "Unassigned"}</small><span className="seat-task-dots">{seat.tasks.slice(0, 4).map(task => <i key={task.id} className={`dot-${task.status}`} title={`${task.title}: ${task.status}`} />)}</span></button>)}</div></div>)}</div>}</section>
      <aside className="panel selected-tasks"><div className="panel-heading"><div><span className="eyebrow">SELECTION</span><h2>{selected?.name ?? "Select a table or seat"}</h2><p>{selected ? `${selected.type === "table" ? "Group" : "Individual"} tasks` : "Task details will appear here"}</p></div></div>{selected ? selectedTasks.length ? selectedTasks.map(task => <div className="floor-task" key={task.id}><b>{task.title}</b><p>{task.description}</p><StatusBadge status={task.status} /><div className="floor-task-progress"><span>{task.completed_subtasks}/{task.total_subtasks} subtasks</span><b>{task.total_subtasks ? Math.round(task.completed_subtasks / task.total_subtasks * 100) : 0}%</b></div></div>) : <div className="empty-state">No tasks assigned here.</div> : <div className="selection-help"><Map size={24} /><span>Choose a table or seat on the floor plan to inspect its assignments.</span></div>}</aside>
    </div>
  </>;
}

function UsersPage() {
  const [users, setUsers] = useState<User[]>([]);
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const refresh = useCallback(() => {
    requests.users().then(({ data }) => setUsers(data)).catch(() => setError("Could not load users."));
  }, []);
  useEffect(() => { refresh(); }, [refresh]);
  const create = async (event: React.FormEvent) => {
    event.preventDefault();
    setSaving(true);
    setError("");
    try {
      await api.post<User>("/users", { username, password });
      setUsername("");
      setPassword("");
      refresh();
    } catch (requestError) {
      const response = (requestError as { response?: { data?: { error?: string } } }).response;
      setError(response?.data?.error ?? "Could not create account.");
    } finally {
      setSaving(false);
    }
  };
  return <>
    <PageTitle eyebrow="ADMINISTRATION" title="Users" description="Manage workspace accounts and seat access." />
    {error && <Notice message={error} />}
    <div className="management-grid">
      <div className="panel"><div className="panel-heading"><div><h2>Workspace members</h2><p>Regular users can see only tasks assigned to their seat or table.</p></div><span className="mini-pill">{users.length} members</span></div><div className="table-scroll"><table><thead><tr><th>USER</th><th>USERNAME</th><th>ROLE</th><th>ACCESS</th></tr></thead><tbody>{users.map(user => <tr key={user.id}><td><div className="member-name"><span className="avatar">{user.username[0].toUpperCase()}</span><b>{user.username}</b></div></td><td>{user.username}</td><td><span className={`role-pill ${user.role}`}>{user.role}</span></td><td>{user.role === "admin" ? "Full workspace access" : "Assigned tasks only"}</td></tr>)}</tbody></table></div></div>
      <section className="panel form-panel"><h2>Create a user account</h2><p>New accounts are regular users. Assign them to a seat from Tables &amp; seats.</p><form onSubmit={create}><label>Username<input autoComplete="off" minLength={3} maxLength={32} value={username} onChange={event => setUsername(event.target.value)} placeholder="e.g. student.name" required /></label><label>Initial password<input autoComplete="new-password" type="password" minLength={12} value={password} onChange={event => setPassword(event.target.value)} required /><small className="field-hint">12-128 characters with uppercase, lowercase, and a number. The user can change it under Account security.</small></label><button className="button primary full" disabled={saving}>{saving ? "Creating…" : <><Plus size={16} /> Create account</>}</button></form></section>
    </div>
  </>;
}

function AccountPage({ onPasswordChanged }: { onPasswordChanged: () => void }) {
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [message, setMessage] = useState("");
  const [saving, setSaving] = useState(false);
  const changePassword = async (event: React.FormEvent) => {
    event.preventDefault();
    setSaving(true);
    setMessage("");
    try {
      await requests.changePassword(currentPassword, newPassword);
      setCurrentPassword("");
      setNewPassword("");
      onPasswordChanged();
    } catch (requestError) {
      const response = (requestError as { response?: { data?: { error?: string } } }).response;
      setMessage(response?.data?.error ?? "Could not change your password.");
    } finally {
      setSaving(false);
    }
  };
  return <><PageTitle eyebrow="ACCOUNT" title="Account security" description="Change your password to keep your account protected." />{message && <Notice message={message} />}<section className="panel form-panel security-form"><h2>Change password</h2><p>Changing your password signs out all active sessions.</p><form onSubmit={changePassword}><label>Current password<input autoComplete="current-password" type="password" value={currentPassword} onChange={event => setCurrentPassword(event.target.value)} required /></label><label>New password<input autoComplete="new-password" type="password" minLength={12} maxLength={128} value={newPassword} onChange={event => setNewPassword(event.target.value)} required /><small className="field-hint">12-128 characters with uppercase, lowercase, and a number.</small></label><button className="button primary" disabled={saving}>{saving ? "Updating…" : "Update password"}</button></form></section></>;
}

export default App;
