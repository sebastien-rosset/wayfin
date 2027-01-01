# Writes the SPEC-0260 test files and what libhdf5 reads in them.
import sys, numpy, h5py

def copy_attrs(a, b):
    for k in a.attrs:
        b.attrs.create(k, data=a.attrs[k], dtype=a.attrs.get_id(k).dtype)

def cut(source, target, feature, rows, cols, steps):
    with h5py.File(source, 'r') as a, h5py.File(target, 'w') as b:
        copy_attrs(a, b)
        a.copy('Group_F', b)
        fa = a[feature]; fb = b.create_group(feature); copy_attrs(fa, fb)
        a.copy(f'{feature}/axisNames', fb, 'axisNames')
        ia = fa[feature + '.01']; ib = fb.create_group(feature + '.01'); copy_attrs(ia, ib)
        lat = ia.attrs['gridOriginLatitude'] + rows.start * ia.attrs['gridSpacingLatitudinal']
        lon = ia.attrs['gridOriginLongitude'] + cols.start * ia.attrs['gridSpacingLongitudinal']
        for k, v in [('gridOriginLatitude', lat), ('gridOriginLongitude', lon),
                     ('numPointsLatitudinal', rows.stop - rows.start),
                     ('numPointsLongitudinal', cols.stop - cols.start),
                     ('numGRP', len(steps)), ('numberOfTimes', len(steps))]:
            if k in ib.attrs:
                ib.attrs.modify(k, v)
        for n, s in enumerate(steps, 1):
            ga = ia[f'Group_{s:03}']; gb = ib.create_group(f'Group_{n:03}'); copy_attrs(ga, gb)
            values = ga['values'][rows, cols]
            gb.create_dataset('values', data=values, dtype=ga['values'].dtype, compression='gzip',
                              chunks=values.shape)

def expect(path, feature):
    with h5py.File(path, 'r') as f:
        i = f[feature][feature + '.01']
        lines = []
        for group in sorted(k for k in i if k.startswith('Group_')):
            time = i[group].attrs['timePoint']
            time = time.decode() if isinstance(time, bytes) else time
            values = i[group]['values'][()]
            for row in range(values.shape[0]):
                for col in range(values.shape[1]):
                    v = values[row, col]
                    numbers = v.tolist()[:2] if feature == 'SurfaceCurrent' else v.tolist()[:1]
                    lines.append(' '.join([time, str(row), str(col)] + [repr(float(x)) for x in numbers]))
    open(path.rsplit('.', 1)[0] + '.expected', 'w').write('\n'.join(lines) + '\n')

data, out = sys.argv[1], sys.argv[2]
cut(f'{data}/sf.h5', f'{out}/s111-1.0-noaa.h5', 'SurfaceCurrent', slice(106, 118), slice(150, 166), [1, 4, 7])
cut(f'{data}/wl.h5', f'{out}/s104-2.0-noaa.h5', 'WaterLevel', slice(102, 114), slice(0, 16), [1, 7, 13])
import os, shutil; shutil.copy(f'{data}/v2.h5', f'{out}/s111-2.0-s100py.h5')
for name, feature in [('s111-1.0-noaa', 'SurfaceCurrent'), ('s104-2.0-noaa', 'WaterLevel'), ('s111-2.0-s100py', 'SurfaceCurrent')]:
    expect(f'{out}/{name}.h5', feature)

# Files that must be refused, each a copy of a good one with one thing changed.
def variant(name, base, change):
    path = f'{out}/refused-{name}.h5'
    shutil.copy(f'{out}/{base}.h5', path)
    with h5py.File(path, 'r+') as f:
        change(f)

def set_attr(where, key, value):
    def change(f):
        o = f[where]
        dtype = o.attrs.get_id(key).dtype if key in o.attrs else None
        if key in o.attrs:
            del o.attrs[key]
        o.attrs.create(key, data=value, dtype=None if isinstance(value, str) else dtype)
    return change

def values(change_one):
    def change(f):
        d = f['SurfaceCurrent/SurfaceCurrent.01/Group_002/values']
        v = d[()]; change_one(v); d[...] = v
    return change

def speed(x):
    def one(v): v['surfaceCurrentSpeed'][0, 0] = x
    return values(one)

def direction(x):
    def one(v): v['surfaceCurrentDirection'][0, 0] = x
    return values(one)

def height(f):
    d = f['WaterLevel/WaterLevel.01/Group_002/values']
    v = d[()]; v['waterLevelHeight'][0, 0] = 150.0; d[...] = v

def flat(f):
    g = f['SurfaceCurrent/SurfaceCurrent.01/Group_002']
    v = g['values'][()].reshape(-1); del g['values']; g.create_dataset('values', data=v)

def second_instance(f):
    f.copy('SurfaceCurrent/SurfaceCurrent.01', f['SurfaceCurrent'], 'SurfaceCurrent.02')

c, w, i = 'SurfaceCurrent', 'WaterLevel', 'SurfaceCurrent/SurfaceCurrent.01'
cur, lvl = 's111-2.0-s100py', 's104-2.0-noaa'
variant('edition', cur, set_attr('/', 'productSpecification', 'INT.IHO.S-111.9.0'))
variant('s104-edition', lvl, set_attr('/', 'productSpecification', 'INT.IHO.S-104.1.1'))
variant('product', cur, set_attr('/', 'productSpecification', 'INT.IHO.S-102.3.0.0'))
variant('coding', cur, set_attr(c, 'dataCodingFormat', 3))
variant('order', cur, set_attr(c, 'sequencingRule.scanDirection', 'latitude,longitude'))
variant('southward', cur, set_attr(i, 'gridSpacingLatitudinal', -0.01))
variant('crs', cur, set_attr('/', 'horizontalCRS', 32610))
variant('crs-1.0', 's111-1.0-noaa', set_attr('/', 'horizontalDatumValue', 4269))
variant('vertical-cs', lvl, set_attr('/', 'verticalCS', 6498))
variant('instances', cur, second_instance)
variant('shape', cur, flat)
variant('steps', cur, set_attr(i, 'numGRP', 4))
variant('times', cur, set_attr(i + '/Group_002', 'timePoint', '20261230T040000Z'))
variant('time-text', cur, set_attr(i + '/Group_002', 'timePoint', '20261330T040000Z'))
variant('huge', cur, set_attr(i, 'numPointsLatitudinal', 4000000000))
# Refused only when the step is read.
variant('speed-high', cur, speed(100.0))
variant('speed-negative', cur, speed(-1.0))
variant('direction', cur, direction(400.0))
variant('height', lvl, height)
# Read: a number that is not finite is no value.
variant('not-finite', cur, speed(float('nan')))

def unwritten(chunks, written):
    def change(f):
        g = f['SurfaceCurrent/SurfaceCurrent.01/Group_002']
        v = g['values'][()]
        del g['values']
        d = g.create_dataset('values', shape=v.shape, dtype=v.dtype, chunks=chunks)
        if written:
            d[:1, :2] = v[:1, :2]
    return change

variant('never-written', cur, unwritten(None, False))
variant('never-written-chunked', cur, unwritten((1, 2), False))
variant('partly-written', cur, unwritten((1, 2), True))
variant('longitude', cur, set_attr(i, 'gridSpacingLongitudinal', 180.0))
variant('depth-sentinel', cur, set_attr('/', 'surfaceCurrentDepth', -9999.0))
variant('depth-huge', cur, set_attr('/', 'surfaceCurrentDepth', 1.0e6))
variant('direction-negative', cur, direction(-1.0))

def low(f):
    d = f['WaterLevel/WaterLevel.01/Group_002/values']
    v = d[()]; v['waterLevelHeight'][0, 0] = -150.0; d[...] = v

variant('height-low', lvl, low)

def own_datum(value, dtype):
    def change(f):
        f['WaterLevel/WaterLevel.01'].attrs.create('verticalDatum', data=value, dtype=dtype)
    return change

variant('own-datum-text', lvl, own_datum('twelve', None))
# Read: an instance's own datum wins.
variant('own-datum', lvl, own_datum(3, 'u2'))

# The same values as other number types: a file may hold either width and either byte order.
def retyped(kind):
    def change(f):
        for name, g in f['SurfaceCurrent/SurfaceCurrent.01'].items():
            if name.startswith('Group_'):
                v = g['values'][()]
                new = numpy.dtype([(field, kind) for field in v.dtype.names])
                del g['values']
                g.create_dataset('values', data=v.astype(new), dtype=new)
    return change
for name, kind in [('wide-little', '<f8'), ('wide-big', '>f8'), ('narrow-big', '>f4')]:
    variant(name, cur, retyped(kind))
    os.rename(f'{out}/refused-{name}.h5', f'{out}/{name}.h5')

# A file that names no area (SPEC-0261).
def unnamed(f):
    del f.attrs['geographicIdentifier']
variant('unnamed', lvl, unnamed)
os.rename(f'{out}/refused-unnamed.h5', f'{out}/unnamed.h5')

# Files that try to use up memory or the stack.
import zlib
G = 'SurfaceCurrent/SurfaceCurrent.01/Group_001'
# A 64 KB chunk that inflates to 64 MiB where 1536 bytes are expected.
path = f'{out}/refused-bomb.h5'; shutil.copy(f'{out}/s111-1.0-noaa.h5', path)
with h5py.File(path, 'r+') as f:
    f[G + '/values'].id.write_direct_chunk((0, 0), zlib.compress(bytes(64 << 20), 9))
# A record type nested 60 deep.
t = numpy.dtype([('a', 'f4')])
for _ in range(60):
    t = numpy.dtype([('a', t)])
path = f'{out}/refused-nested-type.h5'; shutil.copy(f'{out}/s111-1.0-noaa.h5', path)
with h5py.File(path, 'r+') as f:
    del f[G]['values']
    f[G].create_dataset('values', shape=(12, 16), dtype=t)
