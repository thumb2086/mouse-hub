import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";

interface MouseStatus {
  name: string; vid: number; pid: number;
  battery: number | null; charging: boolean; sleeping: boolean; online: boolean;
  dpi: number | null; poll_rate: number | null; updated_at: string;
  remaining_hours: number | null; wireless: boolean; device_type: string;
  connection_mode: string;
}
interface DisplayConfig {
  vid: number; pid: number;
  show_battery: boolean; show_charging: boolean; show_dpi: boolean;
  show_poll_rate: boolean; show_sleeping: boolean; show_remaining: boolean;
  show_tray: boolean;
}
interface AppConfig { displays: DisplayConfig[]; }
interface BatterySample { battery: number; timestamp: string; }
interface PluginEntry {
  name: string; version: string; author: string | null; description: string | null;
  vid: number; pid: number; device_type: string; wireless: boolean | null;
  file: string; tags: string[] | null;
}

const hex = (n: number) => "0x" + n.toString(16).toUpperCase().padStart(4, "0");
const DEFAULT_CFG = (vid: number, pid: number): DisplayConfig => ({
  vid, pid, show_battery: true, show_charging: true, show_dpi: true,
  show_poll_rate: true, show_sleeping: true, show_remaining: true, show_tray: true,
});

function DeviceIcon({ online, charging, sleeping, deviceType }: { online: boolean; charging: boolean; sleeping: boolean; deviceType?: string }) {
  const color = !online ? "#555" : charging ? "#3c8" : sleeping ? "#668" : "#aaa";
  if (deviceType === "keyboard") {
    return <svg width="28" height="28" viewBox="0 0 28 28" fill="none">
      <rect x="1" y="4" width="26" height="20" rx="2" stroke={color} strokeWidth="2" />
      {Array.from({ length: 3 }, (_, r) => Array.from({ length: 8 }, (_, c) => <rect key={`${r}-${c}`} x={3 + c * 3} y={7 + r * 5} width="2" height="3" fill={color} opacity="0.5" />))}
    </svg>;
  }
  return <svg width="28" height="36" viewBox="0 0 28 36" fill="none">
    <rect x="4" y="2" width="20" height="32" rx="10" stroke={color} strokeWidth="2" />
    <line x1="14" y1="2" x2="14" y2="14" stroke={color} strokeWidth="2" />
    <rect x="11" y="6" width="6" height="8" rx="1" fill={charging ? "#3c8" : color} opacity={charging ? 0.8 : 0.3} />
  </svg>;
}

function BatteryChart({ samples }: { samples: BatterySample[] }) {
  if (samples.length < 2) return null;
  const w = 200, h = 40, pad = 4;
  const points = samples.map((s, i) => {
    const x = pad + (i / (samples.length - 1)) * (w - pad * 2);
    const y = pad + (1 - s.battery / 100) * (h - pad * 2);
    return `${x},${y}`;
  }).join(" ");
  return <svg className="battery-chart" width={w} height={h}><polyline points={points} fill="none" stroke="#6c8" strokeWidth="2" /></svg>;
}

function MouseCard({ m, cfg, onToggle, history }: { m: MouseStatus; cfg: DisplayConfig; onToggle: (k: keyof DisplayConfig) => void; history: BatterySample[] }) {
  const isKeyboard = m.device_type === "keyboard";
  const batColor = !m.online ? "#555" : m.charging ? "#3c8" : m.battery !== null && m.battery < 20 ? "#e44" : "#eee";
  const modeLabel = m.connection_mode === "wired" ? "有線" : m.connection_mode === "bluetooth" ? "藍牙" : m.connection_mode === "wireless" ? "無線 2.4G" : "";
  // 充電狀態只信任後端 m.charging（有線滑鼠/鍵盤 = false，不會誤報充電）
  const status = !m.online
    ? "離線"
    : cfg.show_sleeping && m.sleeping
    ? "💤 休眠"
    : cfg.show_charging && m.charging
    ? `⚡ 充電中${modeLabel ? `（${modeLabel}）` : ""}`
    : [modeLabel, m.online ? "使用中" : ""].filter(Boolean).join(" · ") || "使用中";
  const toggles: { key: keyof DisplayConfig; label: string }[] = [
    ...(m.wireless ? [{ key: "show_battery" as const, label: "電量" }] : []),
    { key: "show_charging", label: "狀態" },
    ...(!isKeyboard ? [{ key: "show_dpi" as const, label: "DPI" }] : []),
    ...(!isKeyboard ? [{ key: "show_poll_rate" as const, label: "回報率" }] : []),
    ...(m.wireless ? [{ key: "show_sleeping" as const, label: "休眠" }] : []),
    ...(m.wireless ? [{ key: "show_remaining" as const, label: "續航" }] : []),
    { key: "show_tray", label: "系統匣" },
  ];
  const rows: { label: string; value: string; show: boolean }[] = [
    { label: "電量", value: m.battery !== null ? `${m.battery}%` : "--", show: cfg.show_battery && m.wireless },
    { label: "狀態", value: status, show: cfg.show_charging || cfg.show_sleeping },
    ...(!isKeyboard ? [{ label: "DPI", value: m.dpi !== null ? `${m.dpi}` : "--", show: cfg.show_dpi }] : []),
    ...(!isKeyboard ? [{ label: "回報率", value: m.poll_rate !== null ? `${m.poll_rate} Hz` : "--", show: cfg.show_poll_rate }] : []),
    { label: "續航", value: m.remaining_hours !== null ? `${m.remaining_hours.toFixed(1)} 小時` : "--", show: cfg.show_remaining && m.wireless },
  ];
  return <div className={`card ${!m.online ? "card-offline" : ""} ${m.charging ? "card-charging" : ""} ${m.battery !== null && m.battery < 20 ? "card-low" : ""}`}>
    <div className="card-header">
      <DeviceIcon online={m.online} charging={m.charging} sleeping={m.sleeping} deviceType={m.device_type} />
      <div className="card-titles"><div className="card-title">{m.name}</div><div className="card-vidpid">{hex(m.vid)}:{hex(m.pid)}</div></div>
    </div>
    {cfg.show_battery && m.wireless && m.battery !== null && <div className="card-battery" style={{ color: batColor }}>{m.battery}%</div>}
    <div className="card-details">{rows.filter(r => r.show).map(r => <div key={r.label} className="detail-row"><span className="detail-label">{r.label}</span><span className="detail-value">{r.value}</span></div>)}</div>
    {cfg.show_remaining && m.wireless && history.length >= 2 && <BatteryChart samples={history} />}
    <div className="card-toggles">{toggles.map(t => <label key={t.key} className="toggle"><input type="checkbox" checked={cfg[t.key] as boolean} onChange={() => onToggle(t.key)} />{t.label}</label>)}</div>
    <div className="card-time">{m.updated_at ? new Date(m.updated_at).toLocaleTimeString("zh-TW") : ""}</div>
  </div>;
}

function App() {
  const [tab, setTab] = useState<"devices" | "plugins" | "settings">("devices");
  const [mice, setMice] = useState<MouseStatus[]>([]);
  const [config, setConfig] = useState<AppConfig>({ displays: [] });
  const [histories, setHistories] = useState<Record<string, BatterySample[]>>({});
  const [lastRefresh, setLastRefresh] = useState<Date>(new Date());
  const [plugins, setPlugins] = useState<PluginEntry[]>([]);
  const [marketplace, setMarketplace] = useState<PluginEntry[]>([]);
  const [pluginMsg, setPluginMsg] = useState("");
  const [mpLoaded, setMpLoaded] = useState(false);

  useEffect(() => {
    invoke<MouseStatus[]>("get_status").then(setMice).catch(console.error);
    invoke<AppConfig>("get_config").then(setConfig).catch(console.error);
    invoke<PluginEntry[]>("list_plugins").then(setPlugins).catch(console.error);
    // 市集：從 GitHub 拉，fallback 用本地清單
    const fallback: typeof marketplace = [];
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 5000);
    fetch("https://raw.githubusercontent.com/thumb2086/mouse-hub-plugins/master/marketplace.json", { signal: ctrl.signal })
      .then(r => r.json()).then(d => setMarketplace(d.plugins?.length ? d.plugins : fallback)).catch(() => setMarketplace(fallback)).finally(() => { clearTimeout(timer); setMpLoaded(true); });
    const un = listen<MouseStatus[]>("status-update", (e) => {
      setMice(e.payload); setLastRefresh(new Date());
      e.payload.forEach(m => { if (m.wireless) invoke<BatterySample[]>("get_battery_history", { vid: m.vid, pid: m.pid }).then(h => setHistories(p => ({ ...p, [`${m.vid}:${m.pid}`]: h }))).catch(() => {}); });
    });
    return () => { un.then(f => f()); };
  }, []);

  const handleRefresh = () => invoke<MouseStatus[]>("refresh_now").then(s => { setMice(s); setLastRefresh(new Date()); }).catch(console.error);
  const handleToggle = (vid: number, pid: number, key: keyof DisplayConfig) => setConfig(prev => {
    const ex = prev.displays.find(d => d.vid === vid && d.pid === pid);
    const base = ex ?? DEFAULT_CFG(vid, pid);
    const updated = { ...base, [key]: !base[key] };
    const displays = ex ? prev.displays.map(d => d.vid === vid && d.pid === pid ? updated : d) : [...prev.displays, updated];
    const next = { displays }; invoke("set_config", { config: next }).catch(console.error); return next;
  });
  const getCfg = (vid: number, pid: number) => config.displays.find(d => d.vid === vid && d.pid === pid) ?? DEFAULT_CFG(vid, pid);
  const handleInstall = (p: PluginEntry) => {
    setPluginMsg("安裝中…");
    invoke("install_plugin", { entry: p }).then(() => {
      setPluginMsg(`已安裝 ${p.name}`);
      invoke<PluginEntry[]>("list_plugins").then(setPlugins).catch(() => {});
    }).catch(e => setPluginMsg(`失敗: ${e}`));
  };

  return <div className="app">
    <div className="app-header">
      <h1>Mouse Hub</h1>
      <div className="tabs">
        <button className={tab === "devices" ? "tab active" : "tab"} onClick={() => setTab("devices")}>裝置</button>
        <button className={tab === "plugins" ? "tab active" : "tab"} onClick={() => setTab("plugins")}>插件</button>
        <button className={tab === "settings" ? "tab active" : "tab"} onClick={() => setTab("settings")}>設定</button>
      </div>
      <button className="refresh-btn" onClick={handleRefresh}>↻</button>
    </div>
    {tab === "devices" && <>
      <div className="cards">{mice.length === 0 ? <div className="empty">讀取中…</div> : mice.map(m => <MouseCard key={`${m.vid}:${m.pid}`} m={m} cfg={getCfg(m.vid, m.pid)} onToggle={k => handleToggle(m.vid, m.pid, k)} history={histories[`${m.vid}:${m.pid}`] ?? []} />)}</div>
      <div className="footer">最後更新：{lastRefresh.toLocaleTimeString("zh-TW")}</div>
    </>}
    {tab === "plugins" && <div className="panel">
      <h2>已安裝插件 ({plugins.length})</h2>
      {plugins.length === 0 ? <div className="empty">無已安裝插件</div> : plugins.map(p => <div key={p.name} className="plugin-item"><span>{p.name} v{p.version}</span><span className="plugin-meta">{p.device_type} {hex(p.vid)}:{hex(p.pid)}</span></div>)}
      <h2>市集</h2>
      {pluginMsg && <div className="plugin-msg">{pluginMsg}</div>}
      {marketplace.length === 0 ? <div className="empty">{mpLoaded ? "暫無社群插件（市集未連線或無資料）" : "市集載入中…"}</div> : marketplace.map(p => <div key={p.name} className="plugin-item"><div><span>{p.name} v{p.version}</span><span className="plugin-meta">{p.description}</span></div><button className="install-btn" onClick={() => handleInstall(p)}>安裝</button></div>)}
    </div>}
    {tab === "settings" && <div className="panel">
      <h2>設定</h2>
      <div className="setting-row">
        <span>輪詢間隔（秒）</span>
        <input type="number" min="1" max="300" defaultValue={5}
          onChange={(e) => invoke("set_poll_interval", { seconds: parseInt(e.target.value) || 5 }).catch(console.error)}
          style={{ width: 60, background: "#333", color: "#eee", border: "1px solid #555", borderRadius: 4, padding: 4 }}
        />
      </div>
      <div className="setting-row"><span>版本</span><span>0.1.0</span></div>
      <div className="setting-row"><span>GitHub</span><a href="https://github.com/thumb2086/mouse-hub" target="_blank">thumb2086/mouse-hub</a></div>
    </div>}
  </div>;
}
export default App;