import axios from "axios";
import type { ClassroomTable, DashboardStats, FloorPlan, Room, Seat, Subtask, Task, User } from "./types";

export const api = axios.create({
  baseURL: import.meta.env.VITE_API_URL ?? "http://127.0.0.1:3000/api",
  withCredentials: true,
});

export const requests = {
  login: (username: string, password: string) => api.post<{ user: User }>("/auth/login", { username, password }),
  me: () => api.get<User>("/auth/me"),
  logout: () => api.post<void>("/auth/logout"),
  changePassword: (current_password: string, new_password: string) =>
    api.post<void>("/auth/password", { current_password, new_password }),
  stats: () => api.get<DashboardStats>("/stats"),
  users: () => api.get<User[]>("/users"),
  rooms: () => api.get<Room[]>("/rooms"),
  createRoom: (name: string, description: string) => api.post<Room>("/rooms", { name, description }),
  tables: (roomId: string) => api.get<ClassroomTable[]>(`/rooms/${roomId}/tables`),
  createTable: (roomId: string, name: string) => api.post<ClassroomTable>(`/rooms/${roomId}/tables`, { name }),
  seats: (tableId: string) => api.get<Seat[]>(`/tables/${tableId}/seats`),
  createSeat: (tableId: string, name: string) => api.post<Seat>(`/tables/${tableId}/seats`, { name }),
  updateSeat: (seatId: string, name: string, user_id: string | null) => api.put<Seat>(`/seats/${seatId}`, { name, user_id }),
  tasks: () => api.get<Task[]>("/tasks"),
  createTask: (payload: object) => api.post<Task>("/tasks", payload),
  updateStatus: (id: string, status: Task["status"]) => api.patch<Task>(`/tasks/${id}/status`, { status }),
  subtasks: (id: string) => api.get<Subtask[]>(`/tasks/${id}/subtasks`),
  completeSubtask: (id: string) => api.patch<Subtask>(`/subtasks/${id}/complete`),
  createSubtask: (id: string, title: string) => api.post<Subtask>(`/tasks/${id}/subtasks`, { title }),
  floorPlan: (id: string) => api.get<FloorPlan>(`/rooms/${id}/floor-plan`),
};
