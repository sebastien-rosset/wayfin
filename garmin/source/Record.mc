import Toybox.Lang;

// One record of SPEC-0232: 20 bytes, little-endian.

const RECORD_LENGTH = 20;

// A mean, rounded and held to what two bytes hold.
function meanOfTwoBytes(values as Array<Number> or Array<Float>, from as Number, to as Number, scale as Number) as Number {
    var sum = 0.0;
    for (var i = from; i < to; i++) {
        sum += (values[i] as Numeric).toFloat();
    }
    var mean = sum * scale / (to - from);
    var rounded = (mean + (mean < 0 ? -0.5 : 0.5)).toNumber();
    return rounded > 32767 ? 32767 : (rounded < -32768 ? -32768 : rounded);
}

// The byte of the tenth of a second, with the helm mark in bits 4 and 5 (SPEC-0236).
function markedTenth(tenth as Number, helm as Number) as Number {
    return tenth | (helm << 4);
}

// `means` are the three of the acceleration in mg, then the three of the turning rate in
// 0.1 deg/s. The bit that marks the oldest record is set when a record is sent.
function encodeRecord(watch as Number, sequence as Number, second as Number, tenth as Number,
        means as Array<Number>) as ByteArray {
    var bytes = new [RECORD_LENGTH]b;
    bytes[0] = watch;
    bytes[1] = sequence & 0xff;
    bytes[2] = (sequence >> 8) & 0xff;
    for (var i = 0; i < 4; i++) {
        bytes[3 + i] = (second >> (8 * i)) & 0xff;
    }
    bytes[7] = tenth;
    for (var i = 0; i < 6; i++) {
        bytes[8 + 2 * i] = means[i] & 0xff;
        bytes[9 + 2 * i] = (means[i] >> 8) & 0xff;
    }
    return bytes;
}
