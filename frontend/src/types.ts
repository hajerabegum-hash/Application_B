export type User = { id: string; username: string; role: "admin" | "user" };
export type DashboardStats = { rooms: number; tables: number; seats: number; tasks: number; completed_tasks: number; pending_tasks: number };
export type Room = { id: string; name: string; description: string; created_at: string };
export type ClassroomTable = { id: string; room_id: string; name: string };
export type Seat = { id: string; table_id: string; name: string; user_id: string | null; username: string | null };
export type Task = {
  id: string; title: string; description: string; status: "todo" | "in_progress" | "done";
  room_id: string; assignment_type: "group" | "individual"; table_id: string | null; seat_id: string | null;
  created_at: string; updated_at: string; assignment_name: string; completed_subtasks: number; total_subtasks: number;
};
export type Subtask = { id: string; task_id: string; title: string; description: string; completed: boolean };
export type FloorSeat = { id: string; name: string; username: string | null; tasks: Task[] };
export type FloorTable = { id: string; name: string; tasks: Task[]; seats: FloorSeat[] };
export type FloorPlan = { room: Room; tables: FloorTable[] };
