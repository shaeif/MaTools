import json, os, itertools

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'canvas')
MONO = "'JetBrains Mono', Consolas, monospace"
SANS = "'Segoe UI Variable Text', 'Segoe UI', Inter, system-ui, sans-serif"
TX, SUB, CTRL, CB, LINE, AC, SOFT, ACT, OK, OKT, ROW = '#1B1B1B', '#5D5D5D', '#FFFFFF', '#E3E3E3', '#8A8A8A', '#005FB8', '#E6F0FA', '#004A90', '#0F7B0F', '#0E6B0E', '#F3F3F3'
WARNBG, WARNT, ERR = '#FFF4CE', '#5C4400', '#C42B1C'
INPUT = f"height: 30px; box-sizing: border-box; padding: 0 8px; border: 1px solid {CB}; border-bottom-color: {LINE}; border-radius: 4px; background: {CTRL}; color: {TX}; font: 12.5px {MONO}; min-width: 0; width: 100%"
SR = "position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0)"

ICONS = {
 'net': '<rect x="9" y="3" width="6" height="5" rx="1"></rect><rect x="3" y="16" width="6" height="5" rx="1"></rect><rect x="15" y="16" width="6" height="5" rx="1"></rect><path d="M12 8v4M6 16v-4h12v4"></path>',
 'server': '<rect x="3" y="4" width="18" height="7" rx="1.5"></rect><rect x="3" y="13" width="18" height="7" rx="1.5"></rect><path d="M7 7.5h.01M7 16.5h.01"></path>',
 'scan': '<circle cx="11" cy="11" r="7"></circle><path d="M21 21l-4.3-4.3"></path><path d="M11 8v3l2 2"></path>',
 'ping': '<path d="M3 12h4l3-8 4 16 3-8h4"></path>',
 'port': '<path d="M9 7V3M15 7V3"></path><rect x="6" y="7" width="12" height="6" rx="1"></rect><path d="M12 13v4a3 3 0 0 1-3 3"></path>',
 'tftp': '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"></path><path d="M9 13h6M13 11l2 2-2 2"></path>',
 'syslog': '<path d="M8 6h13M8 12h13M8 18h13"></path><path d="M3 6h.01M3 12h.01M3 18h.01"></path>',
 'quick': '<path d="M13 2L4 14h7l-1 8 9-12h-7z"></path>',
 'wol': '<path d="M12 3v9"></path><path d="M6.3 6.3a8 8 0 1 0 11.4 0"></path>',
 'layers': '<path d="M12 3l9 5-9 5-9-5z"></path><path d="M3 13l9 5 9-5"></path>',
 'calc': '<rect x="5" y="3" width="14" height="18" rx="2"></rect><path d="M8 7h8M8 11h.01M12 11h.01M16 11h.01M8 15h.01M12 15h.01M16 15h.01"></path>',
 'globe': '<circle cx="12" cy="12" r="9"></circle><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"></path>',
 'chart': '<path d="M4 20V10M10 20V4M16 20v-7M2 20h20"></path>',
 'wifi': '<path d="M2 9a15 15 0 0 1 20 0"></path><path d="M5 12.5a10 10 0 0 1 14 0"></path><path d="M8.5 16a5 5 0 0 1 7 0"></path><path d="M12 19.5h.01"></path>',
 'file': '<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"></path><path d="M14 3v6h6M8 13h8M8 17h5"></path>',
 'gauge': '<path d="M4 18a9 9 0 1 1 16 0"></path><path d="M12 14l4-5"></path>',
 'share': '<circle cx="6" cy="12" r="2.5"></circle><circle cx="18" cy="6" r="2.5"></circle><circle cx="18" cy="18" r="2.5"></circle><path d="M8.2 10.8l7.6-3.6M8.2 13.2l7.6 3.6"></path>',
 'toolbox': '<rect x="3" y="7" width="18" height="13" rx="2"></rect><path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2M3 13h18"></path>',
 'shield': '<path d="M12 3l8 3v6c0 4.5-3.4 8-8 9-4.6-1-8-4.5-8-9V6l8-3z"></path><path d="M8.5 12.5l2.5 2.5 4.5-5"></path>',
 'nbr': '<rect x="2" y="9" width="7" height="6" rx="1"></rect><rect x="15" y="9" width="7" height="6" rx="1"></rect><path d="M9 12h6"></path><path d="M5.5 9V5h13v4"></path>',
 'plus': '<path d="M12 5v14M5 12h14"></path>',
 'check': '<path d="M5 12.5l4.5 4.5L19 7.5"></path>',
 'x': '<path d="M6 6l12 12M18 6L6 18"></path>',
 'chev': '<path d="M6 9l6 6 6-6"></path>',
 'copy': '<rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V5a2 2 0 0 1 2-2h10"></path>',
 'ext': '<path d="M14 4h6v6M20 4l-9 9"></path><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"></path>',
 'play': '<path d="M7 5l12 7-12 7z"></path>',
 'refresh': '<path d="M20 12a8 8 0 1 1-2.34-5.66"></path><path d="M20 4v5h-5"></path>',
 'lock': '<rect x="5" y="11" width="14" height="9" rx="1.5"></rect><path d="M8 11V8a4 4 0 0 1 8 0v3"></path>',
 'warn': '<path d="M12 3l10 18H2L12 3z"></path><path d="M12 10v5M12 18h.01"></path>',
 'trash': '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"></path>',
 'terminal': '<rect x="3" y="4" width="18" height="16" rx="2"></rect><path d="M7 9l3 3-3 3M12 15h5"></path>',
 'monitor': '<rect x="3" y="4" width="18" height="12" rx="2"></rect><path d="M8 20h8M12 16v4"></path>',
 'pause': '<path d="M8 5v14M16 5v14"></path>',
 'folder': '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"></path>',
 'down': '<path d="M12 4v14M6 12l6 6 6-6"></path>',
 'up': '<path d="M12 20V6M6 12l6-6 6 6"></path>',
}

_ids = itertools.count(1)
def nid(p='f'):
    return f'{p}{next(_ids)}'

def svg(name, size=14, color='currentColor', sw=2, style=''):
    st = f' style="{style}"' if style else ''
    return f'<svg aria-hidden="true" width="{size}" height="{size}" viewBox="0 0 24 24" fill="none" stroke="{color}" stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round"{st}>{ICONS[name]}</svg>'

def more_btn():
    return (f'<button aria-label="More options" style="width: 28px; height: 28px; border: 0; border-radius: 4px; background: transparent; display: flex; align-items: center; justify-content: center; color: {SUB}">'
            '<svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="currentColor"><circle cx="5" cy="12" r="1.6"></circle><circle cx="12" cy="12" r="1.6"></circle><circle cx="19" cy="12" r="1.6"></circle></svg></button>')

def track(on, w=36):
    h = 18 if w == 36 else 20
    left = f'{w-15}px' if on else '3px'
    top = (h - 10) // 2 - 1
    return (f'<span style="position: relative; width: {w}px; height: {h}px; border-radius: {h//2}px; box-sizing: border-box; border: 1px solid {AC if on else LINE}; background: {AC if on else "transparent"}; flex: none">'
            f'<span style="position: absolute; top: {top}px; left: {left}; width: 10px; height: 10px; border-radius: 50%; background: {"#FFFFFF" if on else LINE}"></span></span>')

def head_switch(label, on):
    return (f'<button aria-pressed="{"true" if on else "false"}" style="height: 28px; display: flex; align-items: center; gap: 8px; padding: 0 4px; border: 0; background: transparent; color: {TX}; font-size: 12px; font-weight: 600">{label}{track(on)}</button>')

def hdr(title, icon, right=''):
    return (f'<div style="display: flex; align-items: center; gap: 8px; height: 28px; flex: none">'
            f'<div style="width: 20px; height: 20px; border-radius: 4px; background: {AC}; display: flex; align-items: center; justify-content: center">{svg(icon, 13, "#FFFFFF", 2.2)}</div>'
            f'<div style="font-size: 13px; font-weight: 600; flex: 1">{title}</div>{right}{more_btn()}</div>')

def label(text, extra=''):
    return f'<span style="font-size: 11px; color: {SUB}{"; " + extra if extra else ""}">{text}</span>'

def inp(lab, value='', ph='', flex='1', hide=False, mono=True, width=None):
    i = nid()
    l = f'<label for="{i}" style="{SR}">{lab}</label>' if hide else f'<label for="{i}" style="font-size: 11px; color: {SUB}">{lab}</label>'
    st = INPUT if mono else INPUT.replace(f'font: 12.5px {MONO}', f'font: 12.5px {SANS}')
    wrap = f'width: {width}px; flex: none' if width else f'flex: {flex}'
    return f'<div style="display: flex; flex-direction: column; gap: 3px; {wrap}; min-width: 0">{l}<input id="{i}" value="{value}" placeholder="{ph}" style="{st}"></div>'

def sel(lab, options, flex='1', hide=False, width=None, bold=False):
    i = nid()
    l = f'<label for="{i}" style="{SR}">{lab}</label>' if hide else f'<label for="{i}" style="font-size: 11px; color: {SUB}">{lab}</label>'
    opts = ''.join(f'<option>{o}</option>' for o in options)
    wrap = f'width: {width}px; flex: none' if width else f'flex: {flex}'
    return (f'<div style="display: flex; flex-direction: column; gap: 3px; {wrap}; min-width: 0">{l}<div style="position: relative">'
            f'<select id="{i}" style="width: 100%; height: 30px; appearance: none; -webkit-appearance: none; box-sizing: border-box; padding: 0 26px 0 8px; border: 1px solid {CB}; border-bottom-color: {LINE}; border-radius: 4px; background: {CTRL}; color: {TX}; font: {"600 " if bold else ""}12.5px {SANS}">{opts}</select>'
            f'{svg("chev", 11, SUB, 2.6, "position: absolute; right: 9px; top: 10px; pointer-events: none")}</div></div>')

def btn(text, kind='secondary', icon=None, aria=None, h=30, extra=''):
    if kind == 'primary':
        st = f'border: 0; background: {AC}; color: #FFFFFF; font-weight: 600'
    elif kind == 'ghost':
        st = f'border: 0; background: transparent; color: {ACT}; font-weight: 600'
    else:
        st = f'border: 1px solid {CB}; background: {CTRL}; color: {TX}'
    a = f' aria-label="{aria}"' if aria else ''
    ic = svg(icon, 14) if icon else ''
    pad = '0' if not text else '0 12px'
    w = f'width: {h}px; ' if not text else ''
    return f'<button{a} style="{w}height: {h}px; padding: {pad}; border-radius: 4px; {st}; font-size: 12.5px; display: flex; align-items: center; justify-content: center; gap: 6px; flex: none{"; " + extra if extra else ""}">{ic}{text}</button>'

def chip(text, on=False, dashed=False):
    if on:
        st = f'border: 1px solid #B3D1F0; background: {SOFT}; color: {ACT}'
    else:
        st = f'border: 1px {"dashed" if dashed else "solid"} {LINE if dashed else CB}; background: transparent; color: {SUB}'
    return f'<button aria-pressed="{"true" if on else "false"}" style="height: 24px; padding: 0 10px; border-radius: 12px; {st}; font-size: 11.5px; font-weight: 500; flex: none">{text}</button>'

def badge(text, tone='accent'):
    c = {'accent': (SOFT, ACT), 'ok': ('#DFF6DD', OKT), 'warn': (WARNBG, WARNT), 'err': ('#FDE7E9', '#A4262C'), 'muted': ('#EDEDED', SUB)}[tone]
    return f'<span style="padding: 1px 8px; border-radius: 10px; background: {c[0]}; color: {c[1]}; font-weight: 600; font-size: 11px; white-space: nowrap; flex: none">{text}</span>'

def dot(color):
    return f'<span style="width: 8px; height: 8px; border-radius: 50%; background: {color}; flex: none"></span>'

def toggle_row(title, on, sub=None):
    s = f'<span style="font-size: 11px; color: {SUB}">{sub}</span>' if sub else ''
    return (f'<button aria-pressed="{"true" if on else "false"}" style="display: flex; align-items: center; gap: 10px; width: 100%; padding: 4px 0; border: 0; background: transparent; color: {TX}; text-align: left">'
            f'<span style="flex: 1; display: flex; flex-direction: column"><span style="font-size: 12.5px">{title}</span>{s}</span>{track(on)}</button>')

def status(text, tone='ok'):
    col = OKT if tone == 'ok' else WARNT
    ic = 'check' if tone == 'ok' else 'warn'
    return f'<span role="status" style="display: flex; align-items: center; gap: 5px; font-size: 12px; color: {col}">{svg(ic, 14, "currentColor", 2.4)}{text}</span>'

def rowf(content, i, h=32, extra=''):
    return f'<div style="display: flex; align-items: center; gap: 8px; min-height: {h}px; padding: 0 6px; border-radius: 4px; background: {ROW if i % 2 == 0 else "transparent"}{"; " + extra if extra else ""}">{content}</div>'

def hstack(*items, gap=8, align='flex-end', extra=''):
    return f'<div style="display: flex; align-items: {align}; gap: {gap}px{"; " + extra if extra else ""}">{"".join(items)}</div>'

def vstack(*items, gap=6, extra=''):
    return f'<div style="display: flex; flex-direction: column; gap: {gap}px{"; " + extra if extra else ""}">{"".join(items)}</div>'

def mono(t, size=12.5, color=TX, extra=''):
    return f'<span style="font: {size}px {MONO}; color: {color}{"; " + extra if extra else ""}">{t}</span>'

def txt(t, size=12.5, color=TX, weight=400, extra=''):
    return f'<span style="font-size: {size}px; color: {color}; font-weight: {weight}{"; " + extra if extra else ""}">{t}</span>'

def ell(t, size=12.5, color=TX, weight=400, monof=False, extra=''):
    f = f'font: {weight} {size}px {MONO}' if monof else f'font-size: {size}px; font-weight: {weight}'
    return f'<span style="{f}; color: {color}; flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis{"; " + extra if extra else ""}">{t}</span>'

def spark(points, w=90, h=22, color=AC, lab='trend'):
    mx = max(points) or 1
    n = len(points)
    pts = ' '.join(f'{round(i*(w-2)/(n-1)+1,1)},{round(h-1-(p/mx)*(h-4),1)}' for i, p in enumerate(points))
    return f'<svg role="img" aria-label="{lab}" width="{w}" height="{h}" viewBox="0 0 {w} {h}" style="flex: none"><polyline points="{pts}" fill="none" stroke="{color}" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"></polyline></svg>'

def bars(level, color=AC):
    out = ''
    for i in range(4):
        hh = 4 + i * 3
        on = i < level
        out += f'<rect x="{i*5}" y="{14-hh}" width="3" height="{hh}" rx="1" fill="{color if on else "#D0D0D0"}"></rect>'
    return f'<svg role="img" aria-label="Signal {level} of 4" width="19" height="14" viewBox="0 0 19 14" style="flex: none">{out}</svg>'

def tabbar():
    return (f'<div role="tablist" style="display: flex; gap: 4px; border-bottom: 1px solid {CB}; flex: none">'
            '<sc-for list="{{tabs}}" as="item" hint-placeholder-count="2">'
            '<button role="tab" aria-selected="{{item.selected}}" onClick="{{item.pick}}" style="height: 32px; padding: 0 12px; border: 0; background: transparent; color: {{item.fg}}; font-size: 12.5px; font-weight: 600; box-shadow: inset 0 -3px 0 {{item.bar}}">{{item.label}}</button>'
            '</sc-for></div>')

def tabpanel(tid, content, first):
    return f'<sc-if value="{{{{is_{tid}}}}}" hint-placeholder-val="{{{{ {"true" if first else "false"} }}}}"><div style="display: flex; flex-direction: column; gap: 10px; flex: 1; min-height: 0">{content}</div></sc-if>'

def tab_script(tabs):
    return ("class Component extends DCLogic {\n  renderVals() {\n"
            f"    const defs = {json.dumps(tabs)};\n"
            "    const tab = (this.state && this.state.tab) || defs[0][0];\n"
            "    const out = { tabs: defs.map(([id, label]) => ({ label, selected: tab === id ? 'true' : 'false', fg: tab === id ? '#1B1B1B' : '#5D5D5D', bar: tab === id ? '#005FB8' : 'transparent', pick: () => this.setState({ tab: id }) })) };\n"
            "    defs.forEach(([id]) => { out['is_' + id] = tab === id; });\n"
            "    return out;\n  }\n}")

STATIC = "class Component extends DCLogic {\n  renderVals() { return {}; }\n}"

def page(fname, title, w, h, body, script=STATIC, aria=None):
    cw, ch = w - 48, h - 48
    html = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>MaTools – {title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&amp;family=JetBrains+Mono:wght@400;500;600&amp;display=swap" rel="stylesheet">
<style>
body{{margin:0}}
a{{color:#005FB8}}a:hover{{color:#003E7A}}
button{{font-family:inherit;cursor:pointer}}
</style>
</helmet>
<div style="width: {w}px; height: {h}px; box-sizing: border-box; padding: 24px; background: #DCE4EC; font-family: {SANS}">
<section aria-label="{aria or title} widget" style="width: {cw}px; height: {ch}px; box-sizing: border-box; background: #FBFBFB; border: 1px solid rgba(0,0,0,0.08); border-radius: 8px; box-shadow: 0 2px 10px rgba(0,0,0,0.10); padding: 12px 16px 16px; display: flex; flex-direction: column; gap: 12px; color: {TX}; overflow: hidden">
{body}
</section>
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
{script}
</script>
</body>
</html>
'''
    with open(os.path.join(OUT, fname), 'w') as f:
        f.write(html)

def footer(*items):
    return f'<div style="margin-top: auto; display: flex; align-items: center; gap: 8px; flex: none">{"".join(items)}</div>'

def spacer():
    return '<span style="flex: 1"></span>'

# ---------------- 1. IP Scanner ----------------
cols = 'grid-template-columns: 14px 112px minmax(0, 1.2fr) 136px minmax(0, 1fr) 44px minmax(0, 1fr); column-gap: 10px'
scan_rows = [
 ('up', '192.168.50.1', 'THIS-PC (you)', '00-E0-4C-68-01-AA', 'Realtek', '0', '67, 69, 514', ''),
 ('up', '192.168.50.2', 'core-sw-01', '00-1B-54-3A-22-10', 'Cisco', '1', '22, 80, 443', ''),
 ('up', '192.168.50.3', 'access-sw-02', '00-1B-54-3A-22-11', 'Cisco', '1', '22, 23', ''),
 ('up', '192.168.50.20', 'printer-2f', '00-1B-A9-4C-5D-6E', 'Brother', '3', '80, 631, 9100', ''),
 ('up', '192.168.50.101', 'DESKTOP-7QK2', '3C-7C-3F-11-22-33', 'ASUSTek', '2', '3389', ''),
 ('up', '192.168.50.104', 'raspberrypi', 'DC-A6-32-0B-44-91', 'Raspberry Pi', '4', '22, 80', 'sel'),
 ('warn', '192.168.50.110', 'IP conflict', '2 MAC addresses', '–', '2', '80', 'conflict'),
 ('up', '192.168.50.150', 'nas.lab', '00-11-32-9A-BC-DE', 'Synology', '1', '80, 443, 5000', ''),
 ('up', '192.168.50.103', 'android-5d1e', 'A4-50-46-9E-01-7C', 'Xiaomi', '38', '–', ''),
]
hdr_cells = ['', 'IP address', 'Hostname', 'MAC address', 'Vendor', 'Ping', 'Open ports']
th = ''.join(f'<span style="font-size: 11px; font-weight: 600; color: {SUB}">{c}</span>' for c in hdr_cells)
trs = ''
for i, (st, ip, host, mac, ven, ms, ports, flag) in enumerate(scan_rows):
    bg = SOFT if flag == 'sel' else (ROW if i % 2 == 0 else 'transparent')
    d = dot(OK) if st == 'up' else svg('warn', 13, '#9D5D00', 2.4)
    hostc = (f'<span style="display: flex; gap: 6px; align-items: center; min-width: 0">{badge("IP conflict", "warn")}</span>' if flag == 'conflict'
             else ell(host, 12.5, TX, 600 if flag == 'sel' else 400))
    trs += (f'<div style="display: grid; {cols}; align-items: center; height: 30px; padding: 0 8px; border-radius: 4px; background: {bg}">'
            f'{d}{mono(ip)}{hostc}{mono(mac, 12, SUB)}{ell(ven, 12, SUB)}{mono(ms + " ms", 12, SUB)}{ell(ports, 12, TX, 400, True)}</div>')
scanner = (
 hdr('IP Scanner', 'scan', badge('Scanning 142 / 254', 'accent')) +
 hstack(inp('From', '192.168.50.1', width=140), inp('To', '192.168.50.254', width=140),
        btn('This subnet', 'secondary'), inp('Ports to check', '22, 80, 443, 3389', flex='1'),
        sel('Speed', ['128 at once', '64 at once', '256 at once'], width=120),
        btn('Stop', 'primary', 'x')) +
 f'<div role="progressbar" aria-label="Scan progress" aria-valuenow="56" aria-valuemin="0" aria-valuemax="100" style="height: 4px; border-radius: 2px; background: {CB}; flex: none"><div style="width: 56%; height: 4px; border-radius: 2px; background: {AC}"></div></div>' +
 hstack(chip('Alive only', True), chip('Has open ports'), chip('Unknown vendors'),
        inp('Search results', '', 'Search IP, name, MAC…', hide=True, mono=False, width=220),
        spacer(), txt('18 alive · 142 scanned', 12, SUB), btn('Export CSV', 'secondary', 'down'), align='center') +
 vstack(f'<div style="display: grid; {cols}; padding: 0 8px; height: 22px; align-items: center">{th}</div>' + trs, gap=0, extra='flex: 1; min-height: 0') +
 f'<div style="display: flex; align-items: center; gap: 8px; padding: 6px 6px 6px 12px; border-radius: 6px; background: {SOFT}; flex: none">'
 f'{txt("raspberrypi · 192.168.50.104", 12.5, TX, 600)}{spacer()}'
 f'{btn("Browser", "secondary", "ext", h=28)}{btn("SSH", "secondary", "terminal", h=28)}{btn("RDP", "secondary", "monitor", h=28)}{btn("Ping", "secondary", "ping", h=28)}{btn("Wake", "secondary", "wol", h=28)}{btn("Reserve in DHCP", "primary", "lock", h=28)}{btn("", "secondary", "copy", "Copy IP and MAC", h=28)}</div>'
)
page('Scanner.dc.html', 'IP scanner', 824, 620, scanner)

# ---------------- 2. Ping & Traceroute ----------------
targets = [
 ('Gateway', '192.168.50.1', [2,1,2,2,1,3,2,1,2,2,1,2], '2 ms', '0%', OK),
 ('Cloudflare DNS', '1.1.1.1', [14,13,15,22,14,13,14,16,13,14,15,14], '14 ms', '0%', OK),
 ('google.com', '142.250.74.46', [18,19,18,40,18,19,22,18,19,18,20,18], '19 ms', '1%', OK),
 ('raspberrypi', '192.168.50.104', [4,5,0,0,4,6,0,5,4,0,4,5], '4 ms', '33%', ERR),
]
tg = ''
for i, (n, ip, pts, avg, loss, c) in enumerate(targets):
    tg += rowf(dot(c) + vstack(txt(n, 12.5, TX, 600), mono(ip, 11.5, SUB), gap=0, extra='flex: 1; min-width: 0') +
               spark(pts, 90, 24, AC if c == OK else ERR, f'Latency trend for {n}') +
               vstack(mono(avg, 12.5), txt(f'loss {loss}', 11, ERR if c == ERR else SUB), gap=0, extra='width: 58px; align-items: flex-end') +
               btn('', 'ghost', 'x', f'Remove {n}', h=26), i, h=46)
ping_tab = (hstack(inp('Add target', '', 'IP or hostname', mono=True), sel('Every', ['1 s', '500 ms', '5 s'], width=84), btn('Add', 'secondary', 'plus')) +
            vstack(tg, gap=2) +
            footer(btn('Stop all', 'primary', 'pause'), btn('Copy results', 'secondary', 'copy'), spacer(), txt('412 sent · started 6 min ago', 11.5, SUB)))
hops = [('1', '192.168.50.1', 'gateway', '1 ms'), ('2', '10.20.0.1', '', '6 ms'), ('3', '100.64.12.1', '', '9 ms'), ('4', '*', 'no reply', '–'),
        ('5', '198.51.100.17', 'core1.isp.example', '12 ms'), ('6', '203.0.113.9', 'edge.example', '15 ms'), ('7', '142.250.74.46', 'google.com', '18 ms')]
hr = ''.join(rowf(mono(n, 12, SUB, 'width: 18px') + mono(ip, 12.5, SUB if ip == '*' else TX, 'width: 120px') + ell(name, 12, SUB) + mono(ms, 12.5), i, h=30) for i, (n, ip, name, ms) in enumerate(hops))
trace_tab = (hstack(inp('Trace to', 'google.com'), sel('Max hops', ['30', '15', '64'], width=84), btn('Trace', 'primary', 'play')) +
             vstack(hr, gap=2) + footer(status('Reached in 7 hops'), spacer(), btn('Copy', 'secondary', 'copy')))
ping = hdr('Ping &amp; Traceroute', 'ping') + tabbar() + tabpanel('ping', ping_tab, True) + tabpanel('trace', trace_tab, False)
page('Ping.dc.html', 'ping and traceroute', 424, 560, ping, tab_script([['ping', 'Ping'], ['trace', 'Traceroute']]), 'Ping and traceroute')

# ---------------- 3. Ports ----------------
pres = [('80', 'Open', 'ok', 'HTTP · "Router login"'), ('443', 'Open', 'ok', 'HTTPS · certificate valid'), ('3389', 'Closed', 'err', 'connection refused'), ('8080', 'Filtered', 'warn', 'no reply in 2 s')]
pr = ''.join(rowf(mono(p, 13, TX, 'width: 44px; font-weight: 600') + badge(s, t) + ell(d, 12, SUB), i, h=34) for i, (p, s, t, d) in enumerate(pres))
check_tab = (hstack(inp('Host', '192.168.50.2'), inp('Ports', '80, 443, 3389, 8080'), sel('Protocol', ['TCP', 'UDP'], width=72)) +
             hstack(btn('Check', 'primary', 'play'), spacer(), txt('From this PC, timeout 2 s', 11.5, SUB), align='center') +
             vstack(pr, gap=2) + footer(txt('Common: ', 11.5, SUB), chip('Web 80, 443'), chip('Remote 22, 3389'), chip('Mail 25, 587')))
lis = [('135', 'TCP', '0.0.0.0', 'svchost · RPC'), ('445', 'TCP', '0.0.0.0', 'System · file sharing'), ('3389', 'TCP', '0.0.0.0', 'svchost · Remote Desktop'),
       ('67', 'UDP', '192.168.50.1', 'MaTools · DHCP'), ('69', 'UDP', '192.168.50.1', 'MaTools · TFTP'), ('514', 'UDP', '0.0.0.0', 'MaTools · Syslog'),
       ('5201', 'TCP', '0.0.0.0', 'iperf3 · server'), ('7680', 'TCP', '0.0.0.0', 'svchost · Delivery Optimization')]
lr = ''.join(rowf(mono(p, 12.5, TX, 'width: 40px; font-weight: 600') + mono(pr_, 11.5, SUB, 'width: 30px') + mono(a, 11.5, SUB, 'width: 92px') + ell(proc, 12), i, h=30) for i, (p, pr_, a, proc) in enumerate(lis))
listen_tab = (hstack(inp('Filter', '', 'Port or program', hide=True, mono=False), sel('Show', ['TCP + UDP', 'TCP', 'UDP'], width=110, hide=True), btn('', 'secondary', 'refresh', 'Refresh'), align='center') +
              vstack(lr, gap=2) + footer(txt('24 listening ports · double-click to end the program', 11.5, SUB)))
ports = hdr('Port Check', 'port') + tabbar() + tabpanel('check', check_tab, True) + tabpanel('listen', listen_tab, False)
page('Ports.dc.html', 'port checker', 424, 560, ports, tab_script([['check', 'Check a port'], ['listen', 'Listening on this PC']]), 'Port checker')

# ---------------- 4. TFTP ----------------
xfers = [('pxelinux.0', '→ 192.168.50.101', 100, 'Sent · 46 KB'), ('core-sw-01-confg.txt', '← 192.168.50.2', 62, 'Receiving · 18 / 29 KB'), ('c2960x-universalk9.bin', '→ 192.168.50.3', 34, 'Sending · 12.1 / 35.6 MB')]
xr = ''
for i, (f, d, p, s) in enumerate(xfers):
    xr += rowf(vstack(hstack(ell(f, 12.5, TX, 600, True), mono(d, 11.5, SUB), align='center') +
                      f'<div style="height: 4px; border-radius: 2px; background: {CB}"><div style="width: {p}%; height: 4px; border-radius: 2px; background: {OK if p == 100 else AC}"></div></div>' +
                      txt(s, 11, SUB), gap=4, extra='flex: 1; min-width: 0; padding: 6px 0'), i)
tftp = (hdr('TFTP Server', 'tftp', head_switch('Running', True)) +
        hstack(inp('Root folder', 'C:\\TFTP', mono=True), btn('', 'secondary', 'folder', 'Choose folder')) +
        hstack(sel('Serve on', ['Ethernet 2 – 192.168.50.1', 'All interfaces'], bold=True), inp('Port', '69', width=60)) +
        vstack(toggle_row('Allow uploads', True, 'Devices can save files here, e.g. config backups'), toggle_row('Overwrite existing files', False), gap=0) +
        hstack(label('Transfers', 'font-weight: 600'), spacer(), btn('Open folder', 'ghost', 'ext', h=24), align='center') +
        vstack(xr, gap=2) +
        footer(txt('Network boot: DHCP options 66/67 point here.', 11.5, SUB), spacer(), f'<a href="Dhcp.dc.html" style="font-size: 12px; font-weight: 600">DHCP options</a>'))
page('Tftp.dc.html', 'TFTP server', 424, 560, tftp)

# ---------------- 5. Syslog ----------------
logs = [('16:42:07', 'core-sw-01', 'Error', 'err', '%LINK-3-UPDOWN: Gi1/0/12 changed state to down'),
        ('16:42:07', 'core-sw-01', 'Notice', 'accent', '%LINEPROTO-5-UPDOWN: Gi1/0/12 line protocol down'),
        ('16:41:55', 'fw-edge', 'Warning', 'warn', 'Blocked TCP 203.0.113.44:51234 → 192.168.50.150:22'),
        ('16:41:30', 'access-sw-02', 'Info', 'muted', '%SYS-6-LOGGINGHOST_STARTSTOP: logging to 192.168.50.1'),
        ]
lg = ''
for i, (t, src, sv, tone, msg) in enumerate(logs):
    lg += rowf(vstack(hstack(mono(t, 11, SUB), txt(src, 11.5, TX, 600), spacer(), badge(sv, tone), align='center') + ell(msg, 11.5, TX, 400, True), gap=2, extra='flex: 1; min-width: 0; padding: 4px 0'), i)
syslog = (hdr('Syslog', 'syslog', head_switch('UDP 514', True)) +
          hstack(chip('Errors', True), chip('Warnings', True), chip('Info', True), chip('Debug'), spacer(), sel('Device', ['All devices', 'core-sw-01', 'fw-edge'], width=120, hide=True), align='center') +
          inp('Search messages', '', 'Search messages…', hide=True, mono=False) +
          vstack(lg, gap=2, extra='flex: 1; min-height: 0; overflow: hidden') +
          f'<div style="display: flex; flex-direction: column; gap: 8px; padding: 10px 12px; border-radius: 6px; border: 1px solid {CB}; background: {CTRL}; flex: none">' +
          hstack(svg('folder', 16, AC), txt('Save to file', 12.5, TX, 600), spacer(), track(True), align='center') +
          hstack(inp('Log folder', 'C:\\Logs\\Syslog'), btn('Browse…', 'secondary', 'folder')) +
          hstack(sel('New file', ['Every day', 'Every hour', 'At 10 MB', 'Never (one file)']), sel('Keep', ['30 days', '7 days', '90 days', 'Forever'], width=110)) +
          hstack(txt('Now writing', 11, SUB), ell('syslog-2026-12-03.log', 11.5, TX, 500, True), txt('2.4 MB', 11, SUB), btn('Open folder', 'ghost', 'ext', h=24), gap=6, align='center') +
          '</div>' +
          footer(btn('Pause', 'secondary', 'pause'), btn('Clear', 'secondary', 'trash'), spacer(), txt('1,204 messages · 6 devices', 11.5, SUB)))
page('Syslog.dc.html', 'syslog receiver', 424, 660, syslog, aria='Syslog receiver')

# ---------------- 6. Quick actions ----------------
def tile_btn(icon, title, sub, warn=False):
    return (f'<button style="height: 58px; box-sizing: border-box; padding: 8px 10px; border-radius: 6px; border: 1px solid {CB}; background: {CTRL}; color: {TX}; display: flex; align-items: center; gap: 10px; text-align: left">'
            f'{svg(icon, 18, "#9D5D00" if warn else AC)}<span style="display: flex; flex-direction: column; min-width: 0"><span style="font-size: 12.5px; font-weight: 600">{title}</span><span style="font-size: 11px; color: {SUB}">{sub}</span></span></button>')
quick = (hdr('Quick Actions', 'quick') +
         label('Fix network', 'font-weight: 600') +
         f'<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px">'
         f'{tile_btn("globe", "Flush DNS", "Clear cached names")}{tile_btn("refresh", "Release / renew", "New IP from DHCP")}'
         f'{tile_btn("trash", "Clear ARP cache", "Forget MAC addresses")}{tile_btn("warn", "Reset network", "Needs a restart", True)}</div>' +
         status('DNS cache flushed · 16:41') +
         f'<div style="border-top: 1px solid {CB}"></div>' +
         label('Firewall', 'font-weight: 600') +
         vstack(toggle_row('Allow ping', True, 'Domain, Private · IPv4 + IPv6'), toggle_row('Remote Desktop', False, 'TCP 3389'),
                toggle_row('File and printer sharing', True, 'Private networks'), toggle_row('Network discovery', True, 'Private networks'), gap=0) +
         hstack(inp('Open a port', '8080', width=90), sel('Protocol', ['TCP', 'UDP'], width=72), inp('Name', 'Web test', mono=False), btn('Open', 'primary')) +
         hstack(chip('TCP 8080 · Web test ×', True), chip('UDP 69 · TFTP ×', True), chip('UDP 514 · Syslog ×', True), gap=6, align='center', extra='flex-wrap: wrap'))
page('Quick.dc.html', 'quick actions', 424, 620, quick, aria='Quick actions')

# ---------------- 7. Wake-on-LAN ----------------
devs = [('nas.lab', 'Synology NAS', '00-11-32-9A-BC-DE', 'Online', OK), ('DESKTOP-7QK2', 'Office PC', '3C-7C-3F-11-22-33', 'Asleep · 2 h', LINE), ('lab-server', 'Hyper-V host', '00-25-90-AB-CD-01', 'Offline · 3 d', LINE)]
dv = ''.join(rowf(dot(c) + vstack(txt(n, 12.5, TX, 600), mono(m, 11, SUB), gap=0, extra='flex: 1; min-width: 0') + txt(s, 11.5, SUB) + btn('Wake', 'secondary', 'wol', h=28), i, h=46) for i, (n, d, m, s, c) in enumerate(devs))
wol = (hdr('Wake-on-LAN', 'wol') + label('Saved devices', 'font-weight: 600') + vstack(dv, gap=2) +
       f'<div style="border-top: 1px solid {CB}"></div>' +
       hstack(inp('Name', 'Lab PC 3', mono=False), inp('MAC address', '70-85-C2-11-22-44')) +
       hstack(inp('Send to', '192.168.50.255'), sel('Port', ['9', '7'], width=64), btn('Save', 'secondary'), btn('Wake', 'primary', 'wol')) +
       footer(status('Magic packet sent to nas.lab'), spacer(), txt('Online again in 40 s', 11.5, SUB)))
page('Wol.dc.html', 'wake-on-LAN', 424, 500, wol, aria='Wake-on-LAN')

# ---------------- 8. Extra IPs ----------------
ips = [('192.168.50.1', '/24', 'Main address', True), ('192.168.0.250', '/24', 'Reach devices at 192.168.0.1', False), ('10.1.1.250', '/24', 'Old switch default range', False)]
ir = ''.join(rowf(mono(ip, 13, TX, 'font-weight: 600') + mono(p, 12.5, SUB) + ell(n, 11.5, SUB) +
                  (f'<span style="width: 26px; display: flex; justify-content: center; color: {SUB}" title="Main address">{svg("lock", 13)}</span>' if lock else btn('', 'ghost', 'x', f'Remove {ip}', h=26)), i, h=36)
             for i, (ip, p, n, lock) in enumerate(ips))
extra = (hdr('Extra IPs', 'layers') +
         sel('Interface', ['Ethernet 2 – static 192.168.50.1/24', 'Ethernet – DHCP', 'Wi-Fi – DHCP'], bold=True) +
         label('Addresses on this interface', 'font-weight: 600') + vstack(ir, gap=2) +
         hstack(inp('Add IP', '172.16.0.250'), inp('Mask or prefix', '24', width=110), btn('Add', 'primary', 'plus')) +
         f'<div style="display: flex; gap: 8px; padding: 8px 10px; border-radius: 4px; background: {SOFT}; font-size: 12px; color: {ACT}">{svg("warn", 14)}<span>Extra IPs need a static main IP. They are kept after a restart.</span></div>' +
         footer(btn('Remove all extra', 'secondary', 'trash')))
page('ExtraIp.dc.html', 'extra IPs', 424, 500, extra, aria='Extra IP addresses')

# ---------------- 9. Subnet calculator (interactive) ----------------
subnet_body = (hdr('Subnet Calculator', 'calc') +
 '<div style="display: flex; gap: 8px; align-items: flex-end">'
 f'<div style="display: flex; flex-direction: column; gap: 3px; flex: 1"><label for="sc-in" style="font-size: 11px; color: {SUB}">Address / prefix or mask</label>'
 f'<input id="sc-in" value="{{{{input}}}}" onChange="{{{{onInput}}}}" style="{INPUT}; height: 34px; font-size: 14px"></div></div>'
 f'<div style="display: flex; align-items: center; gap: 10px"><label for="sc-range" style="font-size: 11px; color: {SUB}; width: 48px">Prefix</label>'
 f'<input id="sc-range" type="range" min="1" max="32" value="{{{{prefix}}}}" onChange="{{{{onPrefix}}}}" style="flex: 1; accent-color: {AC}">'
 f'<span style="font: 600 13px {MONO}; width: 34px; text-align: right">/{{{{prefix}}}}</span></div>'
 '<sc-if value="{{bad}}" hint-placeholder-val="{{ false }}">'
 f'<div role="alert" style="padding: 6px 10px; border-radius: 4px; background: #FDE7E9; color: #A4262C; font-size: 12px">Type an address like 192.168.50.10/24 or 10.0.0.1 255.255.0.0</div></sc-if>'
 '<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 2px 12px">'
 '<sc-for list="{{rows}}" as="item" hint-placeholder-count="8">'
 f'<div style="display: flex; flex-direction: column; padding: 5px 8px; border-radius: 4px; background: {ROW}"><span style="font-size: 11px; color: {SUB}">{{{{item.k}}}}</span><span style="font: 500 13px {MONO}">{{{{item.v}}}}</span></div>'
 '</sc-for></div>'
 f'<div style="font: 11.5px {MONO}; color: {SUB}; padding: 0 2px">{{{{maskBin}}}}</div>'
 f'<div style="border-top: 1px solid {CB}"></div>'
 f'<div style="display: flex; align-items: center; gap: 8px"><span style="font-size: 12px; font-weight: 600; flex: 1">Split into smaller subnets</span>'
 f'<label for="sc-split" style="{SR}">Split prefix</label><div style="position: relative; width: 76px">'
 f'<select id="sc-split" value="{{{{splitStr}}}}" onChange="{{{{onSplit}}}}" style="width: 100%; height: 28px; appearance: none; -webkit-appearance: none; padding: 0 22px 0 8px; border: 1px solid {CB}; border-bottom-color: {LINE}; border-radius: 4px; background: {CTRL}; color: {TX}; font: 12.5px {MONO}">'
 '<sc-for list="{{splitOpts}}" as="item" hint-placeholder-count="4"><option value="{{item.v}}">/{{item.v}}</option></sc-for></select>'
 f'{svg("chev", 10, SUB, 2.6, "position: absolute; right: 8px; top: 9px; pointer-events: none")}</div></div>'
 '<div style="display: flex; flex-direction: column; gap: 2px">'
 '<sc-for list="{{subs}}" as="item" hint-placeholder-count="4">'
 f'<div style="display: flex; gap: 8px; padding: 3px 8px; font: 12px {MONO}"><span style="flex: 1">{{{{item.net}}}}</span><span style="color: {SUB}">{{{{item.range}}}}</span></div>'
 '</sc-for>'
 f'<span style="font-size: 11.5px; color: {SUB}; padding: 0 8px">{{{{subMore}}}}</span></div>')
subnet_js = r"""class Component extends DCLogic {
  parse(str) {
    const m = String(str).trim().match(/^(\d{1,3}(?:\.\d{1,3}){3})\s*(?:\/\s*(\d{1,2})|\s+(\d{1,3}(?:\.\d{1,3}){3}))?$/);
    if (!m) return null;
    const oct = m[1].split('.').map(Number);
    if (oct.some((o) => o > 255)) return null;
    const ip = ((oct[0] << 24) | (oct[1] << 16) | (oct[2] << 8) | oct[3]) >>> 0;
    let p = 24;
    if (m[2]) p = Number(m[2]);
    else if (m[3]) {
      const mo = m[3].split('.').map(Number);
      const bits = mo.map((o) => ('00000000' + o.toString(2)).slice(-8)).join('');
      if (!/^1+0*$/.test(bits)) return null;
      p = bits.indexOf('0') === -1 ? 32 : bits.indexOf('0');
    }
    if (p < 1 || p > 32) return null;
    return { ip, p };
  }
  ipStr(n) { return [24, 16, 8, 0].map((s) => (n >>> s) & 255).join('.'); }
  maskOf(p) { return p === 0 ? 0 : (0xFFFFFFFF << (32 - p)) >>> 0; }
  renderVals() {
    const s = Object.assign({ input: '192.168.50.10/24', split: 26 }, this.state || {});
    const r = this.parse(s.input);
    const ok = !!r;
    const ip = ok ? r.ip : 0, p = ok ? r.p : 24;
    const mask = this.maskOf(p), wild = (~mask) >>> 0;
    const net = (ip & mask) >>> 0, bc = (net | wild) >>> 0;
    const hosts = p >= 31 ? (p === 32 ? 1 : 2) : Math.pow(2, 32 - p) - 2;
    const first = p >= 31 ? net : net + 1, last = p >= 31 ? bc : bc - 1;
    const o1 = ip >>> 24, o2 = (ip >>> 16) & 255;
    const priv = o1 === 10 || (o1 === 172 && o2 >= 16 && o2 <= 31) || (o1 === 192 && o2 === 168);
    const cls = o1 < 128 ? 'A' : o1 < 192 ? 'B' : o1 < 224 ? 'C' : o1 < 240 ? 'D' : 'E';
    const rows = ok ? [
      { k: 'Network', v: this.ipStr(net) + '/' + p }, { k: 'Broadcast', v: this.ipStr(bc) },
      { k: 'First host', v: this.ipStr(first) }, { k: 'Last host', v: this.ipStr(last) },
      { k: 'Usable hosts', v: hosts.toLocaleString('en-US') }, { k: 'Subnet mask', v: this.ipStr(mask) },
      { k: 'Wildcard', v: this.ipStr(wild) }, { k: 'Type', v: 'Class ' + cls + (priv ? ' · private' : ' · public') }
    ] : [];
    const maskBin = ok ? 'Mask ' + [24, 16, 8, 0].map((sh) => ('00000000' + ((mask >>> sh) & 255).toString(2)).slice(-8)).join('.') : '';
    const splitOpts = [];
    for (let q = p + 1; q <= Math.min(32, p + 8); q++) splitOpts.push({ v: String(q) });
    const sp = Math.max(p + 1, Math.min(s.split, 32));
    const count = Math.pow(2, sp - p), size = Math.pow(2, 32 - sp);
    const subs = [];
    for (let i = 0; ok && p < 32 && i < Math.min(4, count); i++) {
      const n = (net + i * size) >>> 0, b = (n + size - 1) >>> 0;
      subs.push({ net: this.ipStr(n) + '/' + sp, range: size > 2 ? this.ipStr(n + 1) + ' – ' + this.ipStr(b - 1).split('.').pop() : this.ipStr(n) });
    }
    const self = this;
    return {
      input: s.input, prefix: String(p), bad: !ok, rows, maskBin,
      splitOpts, splitStr: String(sp), subs,
      subMore: ok && p < 32 ? (count > 4 ? 'and ' + (count - 4).toLocaleString('en-US') + ' more · ' : '') + count.toLocaleString('en-US') + ' subnets of ' + (size > 2 ? size - 2 : size) + ' hosts' : '',
      onInput: (e) => self.setState(Object.assign({}, s, { input: e.target.value })),
      onPrefix: (e) => self.setState(Object.assign({}, s, { input: self.ipStr(ip) + '/' + e.target.value, split: Math.max(Number(e.target.value) + 2, s.split) })),
      onSplit: (e) => self.setState(Object.assign({}, s, { split: Number(e.target.value) }))
    };
  }
}"""
page('Subnet.dc.html', 'subnet calculator', 424, 580, subnet_body, subnet_js, 'Subnet calculator')

# ---------------- 10. DNS lookup ----------------
dres = [('System · 192.168.50.1', '192.168.50.20', '3 ms', None), ('Cloudflare · 1.1.1.1', 'No such name (NXDOMAIN)', '12 ms', 'Differs'), ('Google · 8.8.8.8', 'No such name (NXDOMAIN)', '18 ms', 'Differs')]
dr = ''.join(rowf(vstack(hstack(txt(sv, 12, SUB), spacer(), badge(dfx, 'warn') if dfx else '', mono(ms, 11.5, SUB), align='center') + mono(ans, 12.5, TX if not dfx else '#A4262C', 'font-weight: 500'), gap=2, extra='flex: 1; padding: 6px 0'), i) for i, (sv, ans, ms, dfx) in enumerate(dres))
dns = (hdr('DNS Lookup', 'globe') +
       hstack(inp('Name or IP', 'intranet.lab.local'), btn('Look up', 'primary', 'play')) +
       hstack(*[chip(t, t == 'A') for t in ['A', 'AAAA', 'MX', 'TXT', 'CNAME', 'NS', 'PTR', 'SOA']], gap=6, align='center', extra='flex-wrap: wrap') +
       hstack(label('Ask', 'font-weight: 600'), chip('System', True), chip('1.1.1.1', True), chip('8.8.8.8', True), chip('+ Server', dashed=True), gap=6, align='center') +
       vstack(dr, gap=2) +
       f'<div style="display: flex; gap: 8px; padding: 8px 10px; border-radius: 4px; background: {WARNBG}; font-size: 12px; color: {WARNT}">{svg("warn", 14, "currentColor", 2.2, "flex: none; margin-top: 1px")}<span>Only your local DNS knows this name, which is normal for internal names.</span></div>' +
       footer(btn('Flush DNS cache', 'secondary', 'refresh'), spacer(), btn('Copy', 'secondary', 'copy')))
page('Dns.dc.html', 'DNS lookup', 424, 540, dns, aria='DNS lookup')

# ---------------- 11. Traffic ----------------
dn = [3, 4, 6, 5, 9, 12, 11, 14, 10, 8, 12, 15, 13, 12, 9, 11, 14, 12, 10, 12]
upv = [1, 1, 2, 1, 1, 2, 3, 2, 1, 1, 1, 2, 1, 1, 1, 2, 1, 1, 1, 1]
W, H = 328, 96
def poly(v, mx):
    return ' '.join(f'{round(i*W/(len(v)-1),1)},{round(H-2-(x/mx)*(H-10),1)}' for i, x in enumerate(v))
chart = (f'<svg role="img" aria-label="Traffic over the last 60 seconds: download about 12 Mbps, upload about 1 Mbps" width="{W}" height="{H}" viewBox="0 0 {W} {H}" style="flex: none">'
         f'<line x1="0" y1="{H/2}" x2="{W}" y2="{H/2}" stroke="{CB}" stroke-dasharray="3 3"></line><line x1="0" y1="{H-1}" x2="{W}" y2="{H-1}" stroke="{CB}"></line>'
         f'<polygon points="0,{H} {poly(dn, 16)} {W},{H}" fill="{AC}" fill-opacity="0.12"></polygon>'
         f'<polyline points="{poly(dn, 16)}" fill="none" stroke="{AC}" stroke-width="2" stroke-linejoin="round"></polyline>'
         f'<polyline points="{poly(upv, 16)}" fill="none" stroke="#C25E00" stroke-width="2" stroke-linejoin="round"></polyline></svg>')
def big(lbl, val, unit, color, icon):
    return vstack(hstack(svg(icon, 13, color, 2.4), txt(lbl, 11.5, SUB), gap=4, align='center'), hstack(f'<span style="font: 600 24px {MONO}">{val}</span>', txt(unit, 12, SUB), gap=4, align='baseline'), gap=2, extra='flex: 1')
traffic = (hdr('Traffic', 'chart') + sel('Adapter', ['Ethernet – 1 Gbps', 'Wi-Fi – 866 Mbps', 'Ethernet 2 – 2.5 Gbps'], bold=True, hide=True) +
           hstack(big('Download', '12.4', 'Mbps', AC, 'down'), big('Upload', '1.1', 'Mbps', '#C25E00', 'up')) + chart +
           hstack(txt('60 s ago', 11, SUB), spacer(), txt('now', 11, SUB), align='center', extra='margin-top: -8px') +
           f'<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 2px 12px">'
           + ''.join(f'<div style="display: flex; flex-direction: column; padding: 5px 8px; border-radius: 4px; background: {ROW}"><span style="font-size: 11px; color: {SUB}">{k}</span><span style="font: 500 12.5px {MONO}">{v}</span></div>'
                     for k, v in [('Received today', '3.82 GB'), ('Sent today', '412 MB'), ('Public IP', '198.51.100.24'), ('Local IP', '192.168.1.23')]) + '</div>' +
           footer(btn('Copy public IP', 'secondary', 'copy'), spacer(), txt('Updates every second', 11.5, SUB)))
page('Traffic.dc.html', 'traffic monitor', 424, 500, traffic, aria='Traffic monitor')

# ---------------- 12. Wi-Fi ----------------
nets = [('Lab-5G', '5 GHz', '36', 4, 'WPA3', True), ('Lab-2G', '2.4 GHz', '6', 3, 'WPA2', False), ('Guest', '2.4 GHz', '6', 3, 'Open', False),
        ('DIRECT-printer', '2.4 GHz', '6', 2, 'WPA2', False), ('Neighbour-5G', '5 GHz', '149', 2, 'WPA2', False), ('Hidden network', '2.4 GHz', '11', 1, 'WPA2', False)]
nr = ''.join(rowf(bars(lv) + ell(n, 12.5, TX, 600 if c else 400) + (badge('Connected', 'ok') if c else '') + mono(f'{b} · ch {ch}', 11.5, SUB, 'width: 104px; text-align: right') + txt(sec, 11.5, SUB, extra='width: 40px; text-align: right'), i, h=32)
             for i, (n, b, ch, lv, sec, c) in enumerate(nets))
wifi = (hdr('Wi-Fi', 'wifi') +
        f'<div style="display: flex; gap: 12px; align-items: center; padding: 10px 12px; border-radius: 6px; background: {SOFT}">{svg("wifi", 26, AC, 2.2)}'
        + vstack(txt('Lab-5G', 15, TX, 600), txt('Signal 78% · 5 GHz · channel 36 (80 MHz)', 12, ACT), txt('Link 866 Mbps · WPA3-Personal · Wi-Fi 6', 12, ACT), gap=1, extra='flex: 1') + '</div>' +
        hstack(btn('Show saved password', 'secondary', 'lock'), btn('Disconnect', 'secondary'), spacer(), btn('', 'secondary', 'refresh', 'Rescan'), align='center') +
        label('Nearby networks', 'font-weight: 600') + vstack(nr, gap=2) +
        f'<div style="display: flex; gap: 8px; padding: 8px 10px; border-radius: 4px; background: {WARNBG}; font-size: 12px; color: {WARNT}">{svg("warn", 14, "currentColor", 2.2, "flex: none; margin-top: 1px")}<span>2.4 GHz channel 6 is crowded (3 networks). Channel 1 or 11 is clearer.</span></div>')
page('Wifi.dc.html', 'Wi-Fi info', 424, 560, wifi, aria='Wi-Fi info')

# ---------------- 13. Hosts file ----------------
hosts = [(True, '192.168.50.20', 'printer.lab', 'office printer'), (True, '192.168.50.150', 'nas.lab', ''), (True, '127.0.0.1', 'dev.local', 'local web dev'),
         (False, '10.0.0.5', 'old-server.lab', 'moved'), (True, '0.0.0.0', 'ads.example.com', 'blocked')]
hr2 = ''
for i, (on, ip, name, cm) in enumerate(hosts):
    cid = nid('h')
    hr2 += rowf(f'<input id="{cid}" type="checkbox" {"checked=\"checked\"" if on else ""} style="width: 16px; height: 16px; margin: 0; accent-color: {AC}; flex: none"><label for="{cid}" style="{SR}">Enable {name}</label>' +
                mono(ip, 12.5, TX if on else SUB, 'width: 112px') + ell(name, 12.5, TX if on else SUB, 600 if on else 400, True) + txt(cm, 11, SUB) + btn('', 'ghost', 'x', f'Remove {name}', h=26), i, h=34)
hostsw = (hdr('Hosts File', 'file') +
          hstack(inp('Search entries', '', 'Search…', hide=True, mono=False), btn('Open in Notepad', 'secondary', 'ext'), align='center') +
          vstack(hr2, gap=2) +
          hstack(inp('IP address', '192.168.50.3', width=130), inp('Hostname', 'access-sw-02.lab'), btn('Add', 'secondary', 'plus')) +
          toggle_row('Flush DNS after saving', True) +
          footer(btn('Save', 'primary'), btn('Revert', 'secondary'), spacer(), status('Backup saved: hosts.bak')))
page('Hosts.dc.html', 'hosts file editor', 424, 540, hostsw, aria='Hosts file editor')

# ---------------- 14. iperf3 ----------------
secs = [912, 938, 941, 944, 939, 942, 940, 943, 941, 945]
bw, bh = 328, 70
barsvg = ''.join(f'<rect x="{i*33+2}" y="{bh - round(v/1000*(bh-6))}" width="26" height="{round(v/1000*(bh-6))}" rx="2" fill="{AC}" fill-opacity="{0.55 + i*0.045:.2f}"></rect>' for i, v in enumerate(secs))
iperf_client = (hstack(inp('Server', '192.168.50.104'), inp('Port', '5201', width=64)) +
                hstack(sel('Protocol', ['TCP', 'UDP'], width=72), sel('Time', ['10 s', '30 s', '60 s'], width=72), sel('Streams', ['4', '1', '8'], width=72), spacer(), align='flex-end') +
                vstack(toggle_row('Reverse: server sends to me', False), gap=0) +
                hstack(f'<span style="font: 600 30px {MONO}">941</span>', txt('Mbit/s average', 12.5, SUB), spacer(), badge('Done', 'ok'), gap=6, align='baseline') +
                f'<svg role="img" aria-label="Throughput per second, steady around 940 Mbit/s" width="{bw}" height="{bh}" viewBox="0 0 {bw} {bh}">{barsvg}</svg>' +
                hstack(txt('Sent 1.10 GB', 11.5, SUB), txt('Retransmits 12', 11.5, SUB), txt('4 streams', 11.5, SUB), gap=14, align='center') +
                footer(btn('Run again', 'primary', 'play'), btn('Copy result', 'secondary', 'copy')))
iperf_server = (vstack(toggle_row('Server running', True, 'Listening on TCP 5201 · all interfaces'), gap=0) +
                inp('Port', '5201', width=90) +
                label('Recent tests from other PCs', 'font-weight: 600') +
                vstack(*[rowf(mono(ip, 12.5) + ell(when, 11.5, SUB) + mono(r, 12.5, TX, 'font-weight: 600'), i, h=32) for i, (ip, when, r) in enumerate([('192.168.50.101', '2 min ago · TCP 10 s', '936 Mbit/s'), ('192.168.50.150', '1 h ago · TCP 30 s', '2.31 Gbit/s')])], gap=2) +
                footer(txt('Other PCs run: iperf3 -c 192.168.50.1', 11.5, SUB, extra=f'font-family: {MONO}')))
iperf = hdr('Speed Test (iperf3)', 'gauge') + tabbar() + tabpanel('client', iperf_client, True) + tabpanel('server', iperf_server, False)
page('Iperf.dc.html', 'iperf3 speed test', 424, 560, iperf, tab_script([['client', 'Test to a server'], ['server', 'Be the server']]), 'iperf3 speed test')

# ---------------- 15. Internet sharing ----------------
ics = (hdr('Internet Sharing', 'share', head_switch('On', True)) +
       hstack(sel('Share internet from', ['Wi-Fi – 10.0.0.42', 'Ethernet – 192.168.1.23'], bold=True), align='flex-end') +
       f'<div style="display: flex; justify-content: center; color: {SUB}">{svg("down", 16)}</div>' +
       sel('To devices on', ['Ethernet 2 – lab network', 'Ethernet'], bold=True) +
       f'<div role="note" style="display: flex; gap: 8px; padding: 8px 10px; border-radius: 4px; background: {WARNBG}; font-size: 12px; color: {WARNT}">{svg("warn", 14, "currentColor", 2.2, "flex: none; margin-top: 1px")}'
       '<span>Windows sets Ethernet 2 to 192.168.137.1 and runs its own DHCP. Your DHCP Server on Ethernet 2 is paused while sharing is on.</span></div>' +
       hstack(dot(OK), txt('Sharing · 3 devices online', 12.5), spacer(), mono('192.168.137.1', 12.5, SUB), align='center') +
       vstack(toggle_row('NAT mode (advanced)', False, 'Keeps 192.168.50.1 and your DHCP Server. Needs Hyper-V.'), gap=0) +
       footer(btn('Turn off', 'secondary'), spacer(), f'<a href="Dhcp.dc.html" style="font-size: 12px; font-weight: 600">DHCP Server</a>'))
page('Ics.dc.html', 'internet sharing', 424, 500, ics, aria='Internet sharing')
print('ok')


# ---------------- 16. Neighbor discovery ----------------
nb = [('core-sw-01', 'Gi1/0/12', ['CDP', 'LLDP'], '12 s ago', True),
      ('mikrotik-hap', 'ether3', ['MNDP'], '41 s ago', False),
      ('VSP-7254', '1/7', ['SONMP'], '2 min ago', False)]
nr3 = ''
for i, (n, p, prots, ago, sel_) in enumerate(nb):
    bg = SOFT if sel_ else (ROW if i % 2 == 0 else 'transparent')
    nr3 += (f'<button aria-pressed="{"true" if sel_ else "false"}" style="display: flex; align-items: center; gap: 8px; width: 100%; height: 38px; padding: 0 8px; border: 0; border-radius: 4px; background: {bg}; color: {TX}; text-align: left">'
            f'{svg("nbr", 16, AC if sel_ else SUB)}<span style="display: flex; flex-direction: column; flex: 1; min-width: 0"><span style="font-size: 12.5px; font-weight: 600">{n}</span><span style="font: 11px {MONO}; color: {SUB}">port {p}</span></span>'
            + ''.join(badge(x, 'accent') for x in prots) + f'<span style="font-size: 11px; color: {SUB}; width: 58px; text-align: right">{ago}</span></button>')
kv = [('Switch port', 'GigabitEthernet1/0/12'), ('Management IP', '192.168.50.2'), ('Native VLAN', '50'), ('Voice VLAN', '150'),
      ('Platform', 'cisco WS-C2960X-48FPD-L'), ('Software', 'IOS 15.2(7)E8'), ('Capabilities', 'Switch, IGMP'), ('Duplex / speed', 'Full · 1 Gbps'),
      ('PoE', '15.4 W available (LLDP-MED)'), ('Location', 'Rack B3, 2nd floor')]
grid = ''.join(f'<div style="display: flex; flex-direction: column; padding: 5px 8px; border-radius: 4px; background: {ROW}; min-width: 0{"; grid-column: span 2" if i == 0 else ""}">'
               f'<span style="font-size: 11px; color: {SUB}">{k}</span><span style="font: {"600 15px" if i == 0 else "500 12.5px"} {MONO}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{v}</span></div>'
               for i, (k, v) in enumerate(kv))
neigh = (hdr('Neighbor Discovery', 'nbr', head_switch('Listening', True)) +
         sel('Listen on', ['Ethernet – Intel I219-V', 'Ethernet 2 – USB 2.5GbE', 'All wired adapters'], bold=True, hide=True) +
         hstack(*[chip(p, p in ('LLDP', 'CDP', 'MNDP', 'SONMP')) for p in ['LLDP', 'CDP', 'EDP', 'FDP', 'MNDP', 'SONMP']], gap=6, align='center', extra='flex-wrap: wrap') +
         vstack(nr3, gap=2) +
         hstack(txt('core-sw-01 · via CDP and LLDP', 12.5, TX, 600), spacer(), txt('expires in 168 s', 11, SUB), align='center') +
         f'<div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 2px 8px">{grid}</div>' +
         vstack(toggle_row('Announce this PC (send LLDP)', False, 'So the switch shows this PC on its port'), gap=0) +
         footer(btn('Copy summary', 'primary', 'copy'), btn('Open web UI', 'secondary', 'ext'), btn('Ping', 'secondary', 'ping'), spacer(), btn('', 'secondary', 'down', 'Export')))
page('Neighbors.dc.html', 'neighbor discovery', 424, 700, neigh, aria='Neighbor discovery')
print('neighbors ok')

# ---------------- Toolbox launcher (all tools + allow ping) ----------------
tools = [('net', 'IP Config', 'Main.dc.html'), ('server', 'DHCP Server', 'Dhcp.dc.html'), ('scan', 'IP Scanner', 'Scanner.dc.html'), ('ping', 'Ping &amp; Trace', 'Ping.dc.html'),
         ('port', 'Port Check', 'Ports.dc.html'), ('tftp', 'TFTP Server', 'Tftp.dc.html'), ('syslog', 'Syslog', 'Syslog.dc.html'), ('quick', 'Quick Actions', 'Quick.dc.html'),
         ('wol', 'Wake-on-LAN', 'Wol.dc.html'), ('layers', 'Extra IPs', 'ExtraIp.dc.html'), ('calc', 'Subnet Calc', 'Subnet.dc.html'), ('globe', 'DNS Lookup', 'Dns.dc.html'),
         ('chart', 'Traffic', 'Traffic.dc.html'), ('wifi', 'Wi-Fi', 'Wifi.dc.html'), ('file', 'Hosts File', 'Hosts.dc.html'), ('gauge', 'Speed Test', 'Iperf.dc.html'),
         ('share', 'Internet Sharing', 'Ics.dc.html'), ('nbr', 'Neighbors CDP/LLDP', 'Neighbors.dc.html')]
running = {'DHCP Server', 'TFTP Server', 'Syslog', 'Neighbors CDP/LLDP'}
tiles = ''
for ic, name, href in tools:
    d = f'<span style="position: absolute; top: 7px; right: 7px; width: 7px; height: 7px; border-radius: 50%; background: {OK}" title="Running"></span>' if name in running else ''
    tiles += (f'<a href="{href}" style="position: relative; height: 64px; box-sizing: border-box; padding: 8px 6px; border-radius: 6px; border: 1px solid {CB}; background: {CTRL}; color: {TX}; text-decoration: none; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 5px; text-align: center">'
              f'{d}{svg(ic, 18, AC)}<span style="font-size: 11px; font-weight: 600; line-height: 1.15">{name}</span></a>')
tiles += (f'<button style="height: 64px; box-sizing: border-box; border-radius: 6px; border: 1px dashed {LINE}; background: transparent; color: {SUB}; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 5px; font-size: 11px">'
          f'{svg("plus", 16)}Add tool</button>')
tb = (hdr('Network Toolbox', 'toolbox') +
      f'<div style="display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px">{tiles}</div>' +
      f'<div style="border-top: 1px solid {CB}; padding-top: 12px; display: flex; flex-direction: column; gap: 8px">'
      f'<div style="display: flex; align-items: center; gap: 10px">'
      '<svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="{{iconColor}}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="flex: none">' + ICONS['shield'] + '</svg>'
      f'<div style="flex: 1; min-width: 0; display: flex; flex-direction: column"><span style="font-size: 13px; font-weight: 600">Allow ping</span><span style="font-size: 11px; color: {SUB}">{{{{pingSub}}}}</span></div>'
      f'<button aria-pressed="{{{{pingStr}}}}" aria-label="Allow ping" onClick="{{{{togglePing}}}}" style="height: 28px; display: flex; align-items: center; gap: 8px; padding: 0; border: 0; background: transparent; color: {TX}; font-size: 12px; font-weight: 600">{{{{pingLabel}}}}'
      '<span style="position: relative; width: 40px; height: 20px; border-radius: 10px; box-sizing: border-box; border: 1px solid {{trackBorder}}; background: {{trackBg}}"><span style="position: absolute; top: 4px; left: {{knobLeft}}; width: 10px; height: 10px; border-radius: 50%; background: {{knobBg}}"></span></span></button></div>'
      '<div role="group" aria-label="Firewall profiles for ping" style="display: flex; align-items: center; gap: 6px; padding-left: 30px; opacity: {{profOpacity}}">'
      '<sc-for list="{{profiles}}" as="item" hint-placeholder-count="4"><button aria-pressed="{{item.pressed}}" onClick="{{item.toggle}}" disabled="{{item.disabled}}" style="height: 24px; padding: 0 10px; border-radius: 12px; border: 1px solid {{item.border}}; background: {{item.bg}}; color: {{item.fg}}; font-size: 11.5px; font-weight: 500">{{item.label}}</button></sc-for>'
      '</div></div>')
tb_js = r"""class Component extends DCLogic {
  renderVals() {
    const s = Object.assign({ ping: true, prof: { Domain: true, Private: true, Public: false, IPv6: true } }, this.state || {});
    const on = s.ping;
    const names = ['Domain', 'Private', 'Public'].filter((n) => s.prof[n]);
    const sub = on
      ? (names.length ? 'Answers pings on ' + names.join(', ') + (s.prof.IPv6 ? ' · IPv4 + IPv6' : ' · IPv4') : 'No network type selected')
      : 'Blocked: this PC won’t answer pings';
    const profiles = ['Domain', 'Private', 'Public', 'IPv6'].map((n) => {
      const p = !!s.prof[n];
      return {
        label: n, pressed: p ? 'true' : 'false', disabled: !on,
        bg: p ? '#E6F0FA' : 'transparent', fg: p ? '#004A90' : '#5D5D5D', border: p ? '#B3D1F0' : '#E3E3E3',
        toggle: () => this.setState({ ping: s.ping, prof: Object.assign({}, s.prof, { [n]: !p }) })
      };
    });
    return {
      pingStr: on ? 'true' : 'false', pingLabel: on ? 'On' : 'Off', pingSub: sub,
      iconColor: on ? '#0F7B0F' : '#8A8A8A',
      trackBg: on ? '#005FB8' : 'transparent', trackBorder: on ? '#005FB8' : '#8A8A8A',
      knobBg: on ? '#FFFFFF' : '#8A8A8A', knobLeft: on ? '24px' : '4px',
      togglePing: () => this.setState({ ping: !on, prof: s.prof }),
      profOpacity: on ? '1' : '0.5',
      profiles
    };
  }
}"""
page('Toolbox.dc.html', 'toolbox', 424, 600, tb, tb_js, 'Network toolbox')
print('toolbox ok')

# ---------------- Small widgets (228 x 228, same style as Small.dc.html) ----------------
def small_page(fname, title, body, aria):
    html = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>MaTools – {title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&amp;family=JetBrains+Mono:wght@400;500;600&amp;display=swap" rel="stylesheet">
<style>
body{{margin:0}}
a{{color:#005FB8}}a:hover{{color:#003E7A}}
</style>
</helmet>
<div style="width: 228px; height: 228px; box-sizing: border-box; padding: 24px; background: #DCE4EC; font-family: {SANS}">
<section aria-label="{aria} widget" style="width: 180px; height: 180px; box-sizing: border-box; background: #FBFBFB; border: 1px solid rgba(0,0,0,0.08); border-radius: 8px; box-shadow: 0 2px 10px rgba(0,0,0,0.10); padding: 12px 14px 14px; display: flex; flex-direction: column; gap: 8px; color: {TX}; overflow: hidden">
{body}
</section>
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":228,"height":228}}}}'>
{STATIC}
</script>
</body>
</html>
'''
    with open(os.path.join(OUT, fname), 'w') as f:
        f.write(html)

def small_hdr(title, icon):
    return (f'<div style="display: flex; align-items: center; gap: 8px; flex: none">'
            f'<div style="width: 20px; height: 20px; border-radius: 4px; background: {AC}; display: flex; align-items: center; justify-content: center; flex: none">{svg(icon, 13, "#FFFFFF", 2.2)}</div>'
            f'<div style="font-size: 13px; font-weight: 600; flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{title}</div></div>')

def small_state(text, color=OK):
    return f'<div style="display: flex; align-items: center; gap: 6px; font-size: 12px; color: {SUB}; margin-top: 6px; min-width: 0">{dot(color)}{ell(text, 12, SUB)}</div>'

def small_big(t, size=19):
    return f'<div style="font: 500 {size}px {MONO}; letter-spacing: -0.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{t}</div>'

def small_name(t):
    return f'<div style="font-size: 17px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{t}</div>'

def small_foot(content):
    return f'<div style="margin-top: auto; display: flex; align-items: center; gap: 6px; min-width: 0">{content}</div>'

def small_badge(text):
    return f'<span style="padding: 2px 10px; border-radius: 10px; background: {SOFT}; color: {ACT}; font-weight: 600; font-size: 11px; white-space: nowrap">{text}</span>'

# Traffic: live download and upload speed of one adapter.
def speed_row(icon, color, val, lab):
    return (f'<div style="display: flex; align-items: center; gap: 6px">{svg(icon, 14, color, 2.4)}'
            f'<span style="{SR}">{lab}</span><span style="font: 500 19px {MONO}; letter-spacing: -0.5px">{val}</span>{txt("Mbps", 12, SUB)}</div>')
traffic_s = (small_hdr('Traffic', 'chart') + small_state('Ethernet') +
             speed_row('down', AC, '12.4', 'Download') + speed_row('up', '#C25E00', '1.1', 'Upload') +
             small_foot(spark(dn, 150, 22, AC, 'Download over the last 60 seconds')))
small_page('TrafficSmall.dc.html', 'traffic small widget', traffic_s, 'Traffic')

# Wi-Fi: connected network name and signal strength.
wifi_s = (small_hdr('Wi-Fi', 'wifi') + small_state('Connected') + small_name('Lab-5G') +
          hstack(bars(4), f'<span style="font: 500 19px {MONO}; letter-spacing: -0.5px">78%</span>', txt('signal', 12, SUB), gap=6, align='center') +
          small_foot(small_badge('5 GHz · ch 36')))
small_page('WifiSmall.dc.html', 'Wi-Fi small widget', wifi_s, 'Wi-Fi')

# Ping: one target, latest reply time and packet loss.
ping_s = (small_hdr('Ping', 'ping') + small_state('Cloudflare DNS') + small_big('14 ms', 24) +
          hstack(mono('1.1.1.1', 12, SUB), spacer(), txt('loss 0%', 12, SUB), align='center') +
          small_foot(spark([14, 13, 15, 22, 14, 13, 14, 16, 13, 14, 15, 14], 150, 22, AC, 'Reply time trend for Cloudflare DNS')))
small_page('PingSmall.dc.html', 'ping small widget', ping_s, 'Ping')

# Neighbor Discovery: the switch and port this PC is plugged into.
neigh_s = (small_hdr('Neighbor Discovery', 'nbr') + small_state('Ethernet · via CDP') + small_name('core-sw-01') +
           vstack(txt('Port', 11, SUB), small_big('Gi1/0/12'), gap=0) +
           small_foot(small_badge('VLAN 50') + txt('12 s ago', 11, SUB)))
small_page('NeighborsSmall.dc.html', 'neighbor discovery small widget', neigh_s, 'Neighbor discovery')
print('small widgets ok')
