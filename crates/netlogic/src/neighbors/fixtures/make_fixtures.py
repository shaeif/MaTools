# Builds the frame fixtures from the standards (IEEE 802.1AB with the
# 802.1/802.3 and LLDP-MED extensions, Cisco CDP v2):
#   python make_fixtures.py .
# Replace them with frames recorded from real switches when available.
import struct, sys, os
out = sys.argv[1]
mac = lambda s: bytes(int(x,16) for x in s.split(':'))
def tlv(t, v): return struct.pack('!H', (t<<9)|len(v)) + v
def org(oui, sub, v): return tlv(127, mac(oui)+bytes([sub])+v)

def lldp_switch():
    p = b''
    p += tlv(1, b'\x04'+mac('00:1b:54:aa:bb:80'))
    p += tlv(2, b'\x05'+b'Gi1/0/12')
    p += tlv(3, struct.pack('!H',120))
    p += tlv(4, b'GigabitEthernet1/0/12')
    p += tlv(5, b'core-sw-01')
    p += tlv(6, b'Cisco IOS Software, C2960X Software (C2960X-UNIVERSALK9-M), Version 15.2(7)E8, RELEASE SOFTWARE (fc1)')
    p += tlv(7, struct.pack('!HH',0x0014,0x0004))
    addr = b'\x01'+bytes([192,168,50,2])
    p += tlv(8, bytes([len(addr)])+addr+b'\x02'+struct.pack('!I',1)+b'\x00')
    p += org('00:80:c2', 1, struct.pack('!H',50))
    p += org('00:12:0f', 1, b'\x03'+struct.pack('!HH',0x6c01,30))
    # LLDP-MED network policy: voice (1), tagged, VLAN 150, prio 5, DSCP 46
    bits = (0<<23)|(1<<22)|(0<<21)|(150<<9)|(5<<6)|46
    p += org('00:12:bb', 2, b'\x01'+bits.to_bytes(3,'big'))
    # LLDP-MED location, civic: what=2, country US, CAtype 22 and 27
    ca = bytes([22,7])+b'Rack B3'+bytes([27,9])+b'2nd floor'
    civic = bytes([2])+b'US'+ca
    p += org('00:12:bb', 3, b'\x02'+bytes([len(civic)])+civic)
    # LLDP-MED extended power: PSE, primary, high; 15.4 W
    p += org('00:12:bb', 4, bytes([0b00010010])+struct.pack('!H',154))
    p += org('00:12:bb', 10, b'WS-C2960X-48FPD-L')
    p += tlv(0, b'')
    return mac('01:80:c2:00:00:0e')+mac('00:1b:54:aa:bb:8c')+b'\x88\xcc'+p

def lldp_minimal(ttl):
    p = tlv(1, b'\x04'+mac('4c:5e:0c:11:22:33'))
    p += tlv(2, b'\x03'+mac('4c:5e:0c:11:22:36'))
    p += tlv(3, struct.pack('!H',ttl))
    p += tlv(0, b'')
    # Behind an 802.1Q tag (VLAN 10).
    return mac('01:80:c2:00:00:0e')+mac('4c:5e:0c:11:22:36')+b'\x81\x00'+struct.pack('!H',10)+b'\x88\xcc'+p

def checksum(data):
    if len(data)%2: data += b'\x00'
    s = sum(struct.unpack('!%dH'%(len(data)//2), data))
    while s>>16: s=(s&0xffff)+(s>>16)
    return (~s)&0xffff

def ctlv(t, v): return struct.pack('!HH', t, len(v)+4)+v
def cdp_addrs(ips):
    v = struct.pack('!I', len(ips))
    for ip in ips:
        v += b'\x01\x01\xcc'+struct.pack('!H',4)+bytes(ip)
    return v

def cdp_switch():
    body = b''
    body += ctlv(1, b'core-sw-01.lab.local')
    body += ctlv(2, cdp_addrs([[192,168,50,2]]))
    body += ctlv(3, b'GigabitEthernet1/0/12')
    body += ctlv(4, struct.pack('!I',0x28))
    body += ctlv(5, b'Cisco IOS Software, C2960X Software (C2960X-UNIVERSALK9-M), Version 15.2(7)E8, RELEASE SOFTWARE (fc1)\nTechnical Support: http://www.cisco.com/techsupport')
    body += ctlv(6, b'cisco WS-C2960X-48FPD-L')
    body += ctlv(9, b'LAB')
    body += ctlv(10, struct.pack('!H',50))
    body += ctlv(11, b'\x01')
    body += ctlv(14, b'\x01'+struct.pack('!H',150))
    body += ctlv(0x1a, struct.pack('!HHII',0,1,15400,15400))
    body += ctlv(0x16, cdp_addrs([[192,168,50,2]]))
    head = bytes([2,180])
    c = checksum(head+b'\x00\x00'+body)
    cdp = head+struct.pack('!H',c)+body
    llc = b'\xaa\xaa\x03\x00\x00\x0c\x20\x00'
    payload = llc+cdp
    return mac('01:00:0c:cc:cc:cc')+mac('00:1b:54:aa:bb:8c')+struct.pack('!H',len(payload))+payload

def cdp_phone():
    body = ctlv(1, b'SEP001122334455')
    body += ctlv(3, b'Port 1')
    body += ctlv(4, struct.pack('!I',0x490))
    body += ctlv(6, b'Cisco IP Phone 8841')
    body += ctlv(5, b'sip88xx.14-1-1-0001-125')
    head = bytes([2,180])
    c = checksum(head+b'\x00\x00'+body)
    payload = b'\xaa\xaa\x03\x00\x00\x0c\x20\x00'+head+struct.pack('!H',c)+body
    return mac('01:00:0c:cc:cc:cc')+mac('00:11:22:33:44:55')+struct.pack('!H',len(payload))+payload

def write(name, frame):
    h = frame.hex()
    lines = [h[i:i+64] for i in range(0,len(h),64)]
    open(os.path.join(out,name),'w',newline='\n').write('\n'.join(lines)+'\n')

write('lldp-cisco-2960x.hex', lldp_switch())
write('lldp-minimal-tagged.hex', lldp_minimal(120))
write('lldp-shutdown.hex', lldp_minimal(0))
write('cdp-cisco-2960x.hex', cdp_switch())
write('cdp-ip-phone.hex', cdp_phone())
print('ok')
