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
  device_name: string;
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

export interface IntegrationStripInfo {
  index: number;
  channels: string;
  label: string;
  device_name: string;
  insert_on: boolean;
  plugin_count: number;
  recommended: boolean;
}

export interface IntegrationCheckPayload {
  vm_installed: boolean;
  asio_driver_registered: boolean;
  vm_running: boolean;
  vm_type: string;
  vm_insert_supported: boolean;
  asio_connected: boolean;
  asio_error: string | null;
  conflicting_host: string | null;
  strips: IntegrationStripInfo[];
  vst3_dir: string;
  vst3_dir_exists: boolean;
  has_thaaan_amp: boolean;
}

export interface AutoIntegrateResult {
  vm_type: string;
  patched_strips: number[];
  asio_connected: boolean;
  sample_rate: number;
  buffer_size: number;
  message: string;
}
