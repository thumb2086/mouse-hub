"""Mouse Hub CLI — 驗證所有裝置數據。
用法：python cli.py verify
"""
import hid, sqlite3, json, os, sys

def hexdump(d): return " ".join(f"{x:02X}" for x in bytes(d)[:20])

def read_aj179():
    for d in hid.enumerate(0x249A, 0x5C2F):
        if d.get("interface_number") == 2:
            dev = hid.device(); dev.open_path(d["path"]); dev.set_nonblocking(False)
            for _ in range(10):
                try: r = dev.read(64, 30)
                except: break
            dev.write(bytes([0x00, 0x10] + [0]*31))
            r = dev.read(64, 1000)
            # 驗證 opcode，殘留重試
            for _ in range(5):
                if r and r[0] == 0x10:
                    break
                for _ in range(30):
                    rr = dev.read(64, 10)
                    if not rr: break
                dev.write(bytes([0x00, 0x10] + [0]*31))
                r = dev.read(64, 1000)
            bat = r[13] if r and len(r) > 13 and r[0] == 0x10 else None
            chg = (r[14] & 1) == 0 if r and len(r) > 14 and r[0] == 0x10 else False
            dev.close()
            # DB
            db = os.path.join(os.environ["LOCALAPPDATA"], "AJAZZ Driver (X) Files", "db", "mouse_aj179 v2_data.db")
            dpi = poll = None
            if os.path.exists(db):
                c = sqlite3.connect(db).cursor()
                idx = c.execute("SELECT value FROM t_configdata WHERE profile=1 AND key='dpi_index'").fetchone()
                if idx:
                    dpi = c.execute(f"SELECT value FROM t_configdata WHERE profile=1 AND key='dpi_group{idx[0]}_value'").fetchone()
                    dpi = dpi[0] if dpi else None
                rate = c.execute("SELECT value FROM t_configdata WHERE profile=1 AND key='report_rate'").fetchone()
                poll = {1:1000,2:500,4:250,8:125}.get(int(rate[0])) if rate else None
            return f"AJ179: bat={bat}% charging={chg} DPI={dpi} poll={poll}Hz"
    return "AJ179: not found"

def read_pilo():
    for d in hid.enumerate(0x30FA, 0x1701):
        if d.get("usage_page") == 0xFF01:
            dev = hid.device(); dev.open_path(d["path"]); dev.set_nonblocking(False)
            r = dev.get_feature_report(0x07, 32)
            dpi = {0:1200,2:2400,4:3600,6:7200}.get(r[9], 1200) if r else None
            dev.close()
            return f"Pilo: DPI={dpi} poll=125Hz"
    return "Pilo: not found"

def read_g502():
    for d in hid.enumerate(0x046D, 0xC08B):
        if d.get("usage_page") == 0xFF00:
            db = os.path.join(os.environ["LOCALAPPDATA"], "LGHUB", "settings.db")
            dpi = poll = None
            if os.path.exists(db):
                c = sqlite3.connect(db).cursor()
                c.execute("SELECT file FROM data WHERE _id=1")
                d = json.loads(c.fetchone()[0])
                cards = d.get("cards",{}).get("cards",[])
                for card in cards:
                    ms = card.get("mouseSettings",{})
                    dt = ms.get("dpiTable",{})
                    if dt.get("activeDpi"):
                        dpi = dt["activeDpi"]
                        poll = ms.get("reportRate",{}).get("value")
            return f"G502: DPI={dpi} poll={poll}Hz"
    return "G502: not found"

def read_k75():
    for d in hid.enumerate(0x3554, 0xFA09):
        if d.get("usage_page") == 0xFF04:
            dev = hid.device(); dev.open_path(d["path"]); dev.set_nonblocking(False)
            buf = bytearray(32); buf[0] = 0x06
            r = dev.get_feature_report(0x06, 32)
            bat = r[3] if r else None
            dev.close()
            return f"K75: bat={bat}% poll=1000Hz"
    return "K75: not found"

print("=== Mouse Hub verification ===")
print(read_aj179())
print(read_pilo())
print(read_g502())
print(read_k75())