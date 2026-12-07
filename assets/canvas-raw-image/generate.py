import struct, zlib, hashlib, pathlib, math
p = pathlib.Path(__file__).resolve().parent
rows = [['FF0000FF','00FF00FF','0000FFFF','FFFF00FF'],['FF00FFFF','00FFFFFF','FFFFFFFF','FF8000FF'],['8000FFFF','0080FFFF','80FF00FF','FF0080FF'],['408000FF','804000FF','004080FF','FFFFFF80']]
mask = [['FFFFFFFF' if (x,y)!=(1,1) else 'FFFFFF00' for x in range(4)] for y in range(4)]
def png(table):
    def chunk(kind, data): return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data)&0xffffffff)
    raw=b''.join(b'\0'+b''.join(bytes.fromhex(pixel) for pixel in row) for row in table)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',4,4,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(raw,9))+chunk(b'IEND',b'')
for name,table in [('raw-image.png',rows),('mask.png',mask)]: (p/name).write_bytes(png(table))
(p/'raw-image.png.meta').write_text('(\n    schema_version: 2,\n    guid: ((112, 213, 184, 19, 64, 111, 76, 169, 157, 1, 66, 129, 91, 153, 201, 17)),\n    importer: TextureColor,\n    texture: (srgb: true, normal_map: false, generate_mips: false, max_size: 4096),\n)\n', newline='\n')
(p/'mask.png.meta').write_text('(\n    schema_version: 2,\n    guid: ((112, 213, 184, 19, 64, 111, 76, 169, 157, 1, 66, 129, 91, 153, 201, 18)),\n    importer: Sprite,\n    sprite: (pixels_per_unit: 16.0, filter_mode: Nearest, srgb: true),\n)\n', newline='\n')
