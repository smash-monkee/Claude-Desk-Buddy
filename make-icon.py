import struct, zlib
G=["................","................","..############..","..############..","..##o######o##..","..##o######o##..","################","################","..############..","..############..","..############..","...#.#....#.#...","...#.#....#.#...","...#.#....#.#...","................","................"]
S=16; N=256
C={'.':(0,0,0,0),'#':(217,119,87,255),'o':(30,20,16,255)}
raw=b''.join(b'\0'+b''.join(bytes(C[G[y//S][x//S]]) for x in range(N)) for y in range(N))
ch=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
png=b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',N,N,8,6,0,0,0))+ch(b'IDAT',zlib.compress(raw))+ch(b'IEND',b'')
open('src-tauri/icons/icon.png','wb').write(png)
open('src-tauri/icons/icon.ico','wb').write(struct.pack('<HHH',0,1,1)+struct.pack('<BBBBHHII',0,0,0,0,1,32,len(png),22)+png)
