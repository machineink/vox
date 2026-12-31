"""Clips at 120 poses a second. A curve is sampled that finely, then the keys that a straight line between their
neighbours already gives are dropped, so slow parts cost nothing and fast ones are smooth on any screen."""
import numpy as np

RATE = 120
TURN, MOVE = 0.0006, 0.0002                          # how far a kept line may be off: about 0.07 degrees, 0.2 mm


def times(end):
    return np.linspace(0, end, max(2, round(end * RATE) + 1))


def thin(ts, vs, off):
    """The keys to keep, by number."""
    ts, vs = np.asarray(ts, float), np.asarray(vs, float)
    keep, last = [0], 0
    for i in range(2, len(ts)):
        k = np.arange(last + 1, i)
        line = vs[last] + (vs[i] - vs[last]) * ((ts[k] - ts[last]) / (ts[i] - ts[last]))[:, None]
        if np.abs(line - vs[k]).max() > off:
            keep.append(i - 1)
            last = i - 1
    return [*keep, len(ts) - 1]


def smooth(ts, vs, end, loop=False, turn=True):
    """A written track as a curve through its keys, easing through each and never past it, at 120 a second."""
    ts, vs = np.array(ts, float), np.array(vs, float)
    if len(ts) < 3:
        return ts, vs
    if turn:
        for i in range(1, len(vs)):
            if vs[i] @ vs[i - 1] < 0:
                vs[i] = -vs[i]
    # two keys at one moment are a snap: it stays one, a two-thousandth of a second long
    for i in range(1, len(ts)):
        ts[i] = max(ts[i], ts[i - 1] + 0.0005)
    h = np.diff(ts)
    d = np.diff(vs, axis=0) / h[:, None]
    # the slope at a key: none where the motion turns back, else between the slopes either side
    m = np.zeros_like(vs)
    a, b = d[:-1], d[1:]
    with np.errstate(divide="ignore", invalid="ignore"):
        w0, w1 = (2 * h[1:] + h[:-1])[:, None], (h[1:] + 2 * h[:-1])[:, None]
        m[1:-1] = np.where(a * b > 0, (w0 + w1) / (w0 / a + w1 / b), 0)
    if loop:
        a, b = d[-1], d[0]
        m[0] = m[-1] = np.where(a * b > 0, 2 * a * b / np.where(a + b == 0, 1, a + b), 0)
    else:
        m[0], m[-1] = d[0], d[-1]
    ts = np.round(ts, 5)
    t = np.unique(np.concatenate([np.round(times(end), 5), ts]))
    t = t[(t >= ts[0]) & (t <= ts[-1])]
    k = np.clip(np.searchsorted(ts, t, "right") - 1, 0, len(ts) - 2)
    u, hk = ((t - ts[k]) / h[k])[:, None], h[k][:, None]
    v = (1 + 2 * u) * (1 - u) ** 2 * vs[k] + u * (1 - u) ** 2 * hk * m[k] + u * u * (3 - 2 * u) * vs[k + 1] + u * u * (u - 1) * hk * m[k + 1]
    if turn:
        v /= np.linalg.norm(v, axis=1, keepdims=True)
    k = thin(t, v, TURN if turn else MOVE)
    return t[k], v[k]
