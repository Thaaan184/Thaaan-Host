export type PluginFormat = "VST2" | "VST3";

export interface PluginDescriptor {
  id: string;
  name: string;
  vendor: string;
  format: PluginFormat;
  path: string;
}

export interface PluginSlotConfig {
  id: string;
  name: string;
  vendor: string;
  format: PluginFormat;
  path: string;
  bypassed: boolean;
}

export interface StripConfig {
  index: number;
  plugins: PluginSlotConfig[];
}

export interface HostConfig {
  custom_scan_dirs: string[];
  bypass_all: boolean;
  strips: StripConfig[];
}

export interface AsioStatusSnapshot {
  connected: boolean;
  driver_name: string;
  sample_rate: number;
  buffer_size: number;
  cpu_load_pct: number;
  xrun_count: number;
  sample_format: string;
  last_error: string | null;
  in_peaks: [number, number][];
  out_peaks: [number, number][];
}

export interface VmStripState {
  index: number;
  label: string;
  insert_on: boolean;
  mono: boolean;
  mute: boolean;
  a1: boolean;
  b1: boolean;
  gain_db: number;
}

export interface VmStatusSnapshot {
  connected: boolean;
  vm_type: string;
  error: string | null;
  strips: VmStripState[];
}

export interface HostStatusPayload {
  asio: AsioStatusSnapshot;
  vm: VmStatusSnapshot;
  rack: HostConfig;
  warnings: string[];
}
