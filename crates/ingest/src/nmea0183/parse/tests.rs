//! Tests for SPEC-0005 (NMEA 0183 sentences to typed measurements) and SPEC-0007 (group 1:
//! GLL, GNS, ZDA, HDG, HDM, THS; the second half of this file).
//!
//! Written before the implementation: they fail against the stub in `parse.rs` by design. Every
//! rejection test names the exact error, and every "never panics" test first checks that a known
//! good sentence decodes, so a stub that returns an error for everything cannot pass them.

use std::f64::consts::TAU;

use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;

// --- Sentences and helpers --------------------------------------------------------------------

/// Bodies (the text between `$` and `*`) of the examples used throughout.
const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const RMC_FULL: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A,S";
const MWV: &str = "WIMWV,045.0,R,12.5,N,A";
const MWD: &str = "IIMWD,270.0,T,262.5,M,12.5,N,6.4,M";
const VWR: &str = "IIVWR,075.0,R,12.5,N,6.4,M,23.2,K";
const MTW: &str = "IIMTW,18.5,C";
const VHW: &str = "IIVHW,054.7,T,034.4,M,05.5,N,10.2,K";
const ROT: &str = "HEROT,-11.2,A";
const RSA: &str = "ERRSA,-5.0,A,3.5,A";
const RPM: &str = "ERRPM,S,1,740.0,50.0,A";
const VLW: &str = "VWVLW,123.4,N,5.6,N";
const VLW_FULL: &str = "VWVLW,123.4,N,5.6,N,200.0,N,7.8,N";
const DBK: &str = "SDDBK,34.4,f,10.5,M,5.7,F";
const DBS: &str = "SDDBS,34.4,f,10.5,M,5.7,F";
const GSA: &str = "GPGSA,A,3,04,05,09,12,24,,,,,,,,2.1,1.2,1.7";
const GSA_SYSTEM: &str = "GNGSA,A,3,65,66,67,81,,,,,,,,,1.5,0.9,1.2,2";
const GST: &str = "GPGST,123519.00,1.6,2.4,1.5,87.0,2.1,1.7,3.9";
const DTM: &str = "GPDTM,999,CH95,0.08,N,0.07,E,-47.7,W84";
const DTM_SHORT: &str = "GPDTM,W84,C";
const VBW: &str = "VMVBW,5.1,-0.2,A,5.4,0.3,A";
const VBW_FULL: &str = "VMVBW,5.1,-0.2,A,5.4,0.3,A,-0.1,A,0.2,A";
const TTM: &str = "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,test,T,R,020915,M";
const TLL: &str = "RATLL,1,3646.54266,N,00235.37778,W,test,020915,L,R";
const TLB: &str = "RATLB,1,XXX,2,YYY";
const HSC: &str = "AGHSC,40.1,T,39.0,M";
const VPW: &str = "IIVPW,4.5,N,2.3,M";
const RSD: &str = "RARSD,1.5,10,2.5,20,0.5,30,4.5,40,3.5,50,6,N,H";
const MSK: &str = "GPMSK,293.0,M,100,M,10";
const MSS: &str = "GPMSS,55,27,318.0,100,2";
const ALM: &str = "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001";
const STN: &str = "IISTN,07";
const FSI: &str = "CDFSI,020230,026140,m,5";
const SFI: &str = "CDSFI,1,1,156800,m";
const APA: &str = "GPAPA,A,A,0.10,R,N,V,V,011,M,DEST";
const BEC: &str = "GPBEC,220516,5130.02,N,00046.34,W,213.8,T,218.0,M,4.6,N,EGLM";
const XTR: &str = "GPXTR,0.3,L,N";
const ZFO: &str = "GPZFO,145832,042359,ORIG";
const GTD: &str = "LCGTD,14123.4,26101.2,43222.1,61321.0,79876.5";
const RMA: &str = "LCRMA,A,4917.24,N,12309.57,W,10.5,20.5,5.5,54.7,20.3,E";
const TRF: &str = "GPTRF,123519,230394,4807.04,N,01131.00,E,45,3,120,0.5,11,A";
const HFB: &str = "IIHFB,4.5,M,12.0,M";
const ITS: &str = "IIITS,45.5,M";
const TDS: &str = "IITDS,80,M";
const TFI: &str = "IITFI,1,0,2";
const TPC: &str = "IITPC,-10,M,250,M,60.5,M";
const TPR: &str = "IITPR,300,M,185,P,60.5,M";
const TPT: &str = "IITPT,300,M,185,P,60.5,M";
const GLC: &str = "LCGLC,7980,11000.0,A,14123.4,A,26101.2,A,43222.1,B,61321.0,A,79876.5,A";
const LCD: &str = "LCLCD,7980,012,003,021,004,022,005,023,006,024,007,025,008";
const OLN: &str = "OMOLN,AC,123,045,AD,456,046,BD,789,047";
const DCN: &str = "DEDCN,05,I,16.5,A,C,32.1,A,E,54.9,V,A,A,V,0.2,N,1";
const GXA: &str = "TRGXA,142536.00,4807.04,N,01131.00,E,DEST,11";
const ALF: &str = "VDALF,1,1,0,081000,B,A,V,SAL,001,2,3,0,Bilge high";
const ALC: &str = "RAALC,01,01,05,01,SAL,1,2,3";
const ARC: &str = "RAARC,220516,TCK,002,1,A";
const ACN: &str = "RAACN,220516,TCK,002,1,A,C";
const ALA: &str = "FRALA,143955,FR,OT,00,901,N,V,Comm lost";
const GBS: &str = "GPGBS,131529.00,0.7,0.5,1.0,26,,37.2,20.5";
const GBS_SYSTEM: &str = "GPGBS,235458.00,1.4,1.3,3.1,03,0.2,-21.4,3.8,1,0";
const GRS: &str = "GPGRS,150119.000,1,-0.33,-2.59,3.03,-0.09,-2.98,7.12,-15.6,17.0,,,,";
const GRS_SYSTEM: &str = "GNGRS,104148.00,1,,0.0,2.5,0.0,,2.8,,,,,,,1,5";
const OSD: &str = "IIOSD,274.1,A,270.5,W,5.5,W,090.0,0.8,N";
const MDA: &str = "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M";
const MTA: &str = "WIMTA,21.5,C";
const VWT: &str = "IIVWT,75.0,R,1.0,N,0.51,M,1.85,K";
const GGA: &str = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
const VTG: &str = "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A";
const HDT: &str = "HEHDT,274.07,T";
const DPT: &str = "SDDPT,10.5,0.5";
const DBT: &str = "SDDBT,34.4,f,10.5,M,5.7,F";
const GLL: &str = "GPGLL,4807.038,N,01131.000,E,123519,A,A";
const GNS: &str = "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,,";
const ZDA: &str = "GPZDA,123519.00,23,03,1994,00,00";
const HDG: &str = "HCHDG,98.3,1.2,E,12.6,W";
const HDM: &str = "HCHDM,98.3,M";
const THS: &str = "GPTHS,338.0,A";

const RMC_FIELDS: [&str; 11] = [
    "123519",
    "A",
    "4807.038",
    "N",
    "01131.000",
    "E",
    "022.4",
    "084.4",
    "230394",
    "003.1",
    "W",
];
/// The RMC of NMEA 4.1: the eleven fields, the mode and the navigation status (SPEC-0008).
const RMC_FULL_FIELDS: [&str; 13] = [
    "123519",
    "A",
    "4807.038",
    "N",
    "01131.000",
    "E",
    "022.4",
    "084.4",
    "230394",
    "003.1",
    "W",
    "A",
    "S",
];
const GGA_FIELDS: [&str; 14] = [
    "123519",
    "4807.038",
    "N",
    "01131.000",
    "E",
    "1",
    "08",
    "0.9",
    "545.4",
    "M",
    "46.9",
    "M",
    "",
    "",
];
const VTG_FIELDS: [&str; 9] = ["054.7", "T", "034.4", "M", "005.5", "N", "010.2", "K", "A"];
const HDT_FIELDS: [&str; 2] = ["274.07", "T"];
const DPT_FIELDS: [&str; 2] = ["10.5", "0.5"];
const DBT_FIELDS: [&str; 6] = ["34.4", "f", "10.5", "M", "5.7", "F"];
const GLL_FIELDS: [&str; 7] = ["4807.038", "N", "01131.000", "E", "123519", "A", "A"];
const GNS_FIELDS: [&str; 12] = [
    "123519.00",
    "4807.038",
    "N",
    "01131.000",
    "E",
    "AD",
    "12",
    "0.9",
    "545.4",
    "46.9",
    "",
    "",
];
const ZDA_FIELDS: [&str; 6] = ["123519.00", "23", "03", "1994", "00", "00"];
const HDG_FIELDS: [&str; 5] = ["98.3", "1.2", "E", "12.6", "W"];
const HDM_FIELDS: [&str; 2] = ["98.3", "M"];
const THS_FIELDS: [&str; 2] = ["338.0", "A"];
const MWV_FIELDS: [&str; 5] = ["045.0", "R", "12.5", "N", "A"];
const MWD_FIELDS: [&str; 8] = ["270.0", "T", "262.5", "M", "12.5", "N", "6.4", "M"];
const VWR_FIELDS: [&str; 8] = ["075.0", "R", "12.5", "N", "6.4", "M", "23.2", "K"];
const MTW_FIELDS: [&str; 2] = ["18.5", "C"];
const VHW_FIELDS: [&str; 8] = ["054.7", "T", "034.4", "M", "05.5", "N", "10.2", "K"];
const ROT_FIELDS: [&str; 2] = ["-11.2", "A"];
const RSA_FIELDS: [&str; 4] = ["-5.0", "A", "3.5", "A"];
const RPM_FIELDS: [&str; 5] = ["S", "1", "740.0", "50.0", "A"];
/// The GSA of NMEA 4.11: twelve satellite slots, three dilutions and the GNSS system ID.
const GSA_FIELDS: [&str; 18] = [
    "A", "3", "04", "05", "09", "12", "24", "", "", "", "", "", "", "", "2.1", "1.2", "1.7", "2",
];
const GST_FIELDS: [&str; 8] = [
    "123519.00",
    "1.6",
    "2.4",
    "1.5",
    "87.0",
    "2.1",
    "1.7",
    "3.9",
];
const DTM_FIELDS: [&str; 8] = ["999", "CH95", "0.08", "N", "0.07", "E", "-47.7", "W84"];
const VBW_FIELDS: [&str; 10] = [
    "5.1", "-0.2", "A", "5.4", "0.3", "A", "-0.1", "A", "0.2", "A",
];
const TTM_FIELDS: [&str; 15] = [
    "02", "1.43", "170.5", "T", "0.16", "264.4", "T", "1.42", "36.9", "N", "test", "T", "R",
    "020915", "M",
];
const TLL_FIELDS: [&str; 9] = [
    "1",
    "3646.54266",
    "N",
    "00235.37778",
    "W",
    "test",
    "020915",
    "L",
    "R",
];
const TLB_FIELDS: [&str; 4] = ["1", "XXX", "2", "YYY"];
const HSC_FIELDS: [&str; 4] = ["40.1", "T", "39.0", "M"];
const VPW_FIELDS: [&str; 4] = ["4.5", "N", "2.3", "M"];
const RSD_FIELDS: [&str; 13] = [
    "1.5", "10", "2.5", "20", "0.5", "30", "4.5", "40", "3.5", "50", "6", "N", "H",
];
const MSK_FIELDS: [&str; 5] = ["293.0", "M", "100", "M", "10"];
const MSS_FIELDS: [&str; 5] = ["55", "27", "318.0", "100", "2"];
const ALM_FIELDS: [&str; 15] = [
    "1", "1", "15", "1159", "00", "441D", "4E", "16BE", "FD5E", "A10C9F", "4A2DA4", "686E81",
    "58CBE1", "0A4", "001",
];
const STN_FIELDS: [&str; 1] = ["07"];
const FSI_FIELDS: [&str; 4] = ["020230", "026140", "m", "5"];
const SFI_FIELDS: [&str; 4] = ["1", "1", "156800", "m"];
const APA_FIELDS: [&str; 10] = ["A", "A", "0.10", "R", "N", "V", "V", "011", "M", "DEST"];
const BEC_FIELDS: [&str; 12] = [
    "220516", "5130.02", "N", "00046.34", "W", "213.8", "T", "218.0", "M", "4.6", "N", "EGLM",
];
const XTR_FIELDS: [&str; 3] = ["0.3", "L", "N"];
const ZFO_FIELDS: [&str; 3] = ["145832", "042359", "ORIG"];
const GTD_FIELDS: [&str; 5] = ["14123.4", "26101.2", "43222.1", "61321.0", "79876.5"];
const RMA_FIELDS: [&str; 11] = [
    "A", "4917.24", "N", "12309.57", "W", "10.5", "20.5", "5.5", "54.7", "20.3", "E",
];
const TRF_FIELDS: [&str; 12] = [
    "123519", "230394", "4807.04", "N", "01131.00", "E", "45", "3", "120", "0.5", "11", "A",
];
const HFB_FIELDS: [&str; 4] = ["4.5", "M", "12.0", "M"];
const ITS_FIELDS: [&str; 2] = ["45.5", "M"];
const TDS_FIELDS: [&str; 2] = ["80", "M"];
const TFI_FIELDS: [&str; 3] = ["1", "0", "2"];
const TPC_FIELDS: [&str; 6] = ["-10", "M", "250", "M", "60.5", "M"];
const TPR_FIELDS: [&str; 6] = ["300", "M", "185", "P", "60.5", "M"];
const TPT_FIELDS: [&str; 6] = ["300", "M", "185", "P", "60.5", "M"];
const GLC_FIELDS: [&str; 13] = [
    "7980", "11000.0", "A", "14123.4", "A", "26101.2", "A", "43222.1", "B", "61321.0", "A",
    "79876.5", "A",
];
const LCD_FIELDS: [&str; 13] = [
    "7980", "012", "003", "021", "004", "022", "005", "023", "006", "024", "007", "025", "008",
];
const OLN_FIELDS: [&str; 9] = ["AC", "123", "045", "AD", "456", "046", "BD", "789", "047"];
const DCN_FIELDS: [&str; 16] = [
    "05", "I", "16.5", "A", "C", "32.1", "A", "E", "54.9", "V", "A", "A", "V", "0.2", "N", "1",
];
const GXA_FIELDS: [&str; 7] = ["142536.00", "4807.04", "N", "01131.00", "E", "DEST", "11"];
const ALF_FIELDS: [&str; 13] = [
    "1", "1", "0", "081000", "B", "A", "V", "SAL", "001", "2", "3", "0", "t",
];
const ALC_FIELDS: [&str; 4] = ["01", "01", "05", "00"];
const ARC_FIELDS: [&str; 5] = ["220516", "TCK", "002", "1", "A"];
const ACN_FIELDS: [&str; 6] = ["220516", "TCK", "002", "1", "A", "C"];
const ALA_FIELDS: [&str; 8] = ["143955", "FR", "OT", "00", "901", "N", "V", "t"];
const GBS_FIELDS: [&str; 10] = [
    "131529.00",
    "0.7",
    "0.5",
    "1.0",
    "26",
    "0.2",
    "37.2",
    "20.5",
    "1",
    "5",
];
const GRS_FIELDS: [&str; 16] = [
    "150119", "0", "1.0", "", "", "", "", "", "", "", "", "", "", "-9.5", "2", "A",
];
const OSD_FIELDS: [&str; 9] = ["274.1", "A", "270.5", "W", "5.5", "W", "090.0", "0.8", "N"];

// SPEC-0013 (group 6: navigation sentences).
const APB: &str = "ECAPB,A,A,0.25,L,N,V,V,087.5,T,MARK1,090.0,T,092.0,T";
const BOD: &str = "ECBOD,085.0,T,092.5,M,MARK2,MARK1";
const BWC: &str = "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,A";
const BWR: &str = "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,A";
const RMB: &str = "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A";
const WPL: &str = "ECWPL,4807.04,N,12217.34,W,MARK1";
const XTE: &str = "GPXTE,A,A,0.15,L,N,A";
const WCV: &str = "GPWCV,4.2,N,MARK2,A";
const ZTG: &str = "GPZTG,123519,014530,MARK2";
const AAM: &str = "GPAAM,V,V,0.05,N,MARK1";
const APB_FIELDS: [&str; 14] = [
    "A", "A", "0.25", "L", "N", "V", "V", "087.5", "T", "MARK1", "090.0", "T", "092.0", "T",
];
const BOD_FIELDS: [&str; 6] = ["085.0", "T", "092.5", "M", "MARK2", "MARK1"];
const BWC_FIELDS: [&str; 13] = [
    "123519", "4807.04", "N", "12217.34", "W", "045.0", "T", "052.0", "M", "12.5", "N", "MARK3",
    "A",
];
const RMB_FIELDS: [&str; 14] = [
    "A", "0.30", "R", "MARK1", "MARK2", "4807.04", "N", "12217.34", "W", "2.5", "075.0", "3.2",
    "V", "A",
];
const WPL_FIELDS: [&str; 5] = ["4807.04", "N", "12217.34", "W", "MARK1"];
const XTE_FIELDS: [&str; 6] = ["A", "A", "0.15", "L", "N", "A"];
const WCV_FIELDS: [&str; 4] = ["4.2", "N", "MARK2", "A"];
const ZTG_FIELDS: [&str; 3] = ["123519", "014530", "MARK2"];
const AAM_FIELDS: [&str; 5] = ["V", "V", "0.05", "N", "MARK1"];
// SPEC-0015 (group 7: BWW, WNC, VDR, WDC, WDR, WFM).
const WDC: &str = "GPWDC,1.2,N,MARK2";
const WDR: &str = "GPWDR,1.2,N,MARK2";
const WFM: &str = "GPWFM,A";
const BWW: &str = "IIBWW,085.0,T,092.5,M,MARK2,MARK1";
const WNC: &str = "GPWNC,6.8,N,12.6,K,MARK2,MARK1";
const VDR: &str = "IIVDR,270.0,T,265.0,M,1.2,N";
const BWW_FIELDS: [&str; 6] = ["085.0", "T", "092.5", "M", "MARK2", "MARK1"];
const WNC_FIELDS: [&str; 6] = ["6.8", "N", "12.6", "K", "MARK2", "MARK1"];
const VDR_FIELDS: [&str; 6] = ["270.0", "T", "265.0", "M", "1.2", "N"];
// SPEC-0016 (group 8: GSV, RTE, R00).
const GSV: &str = "GPGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00";
const GSV_LAST: &str = "GLGSV,3,3,09,88,07,028";
const RTE: &str = "GPRTE,2,1,c,ROUTE1,A,B,C";
const R00: &str = "GPR00,A,B,C";
const GSV_FIELDS: [&str; 19] = [
    "3", "1", "11", "03", "03", "111", "00", "04", "15", "270", "00", "06", "01", "010", "00",
    "13", "06", "292", "00",
];
const RTE_FIELDS: [&str; 7] = ["2", "1", "c", "ROUTE1", "A", "B", "C"];
const R00_FIELDS: [&str; 3] = ["A", "B", "C"];
// SPEC-0019 (AIS sentence layer: VDM, VDO).
const VDM: &str = "AIVDM,2,1,3,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0";
const VDO: &str = "AIVDO,1,1,,B,15MwkT1P37G?fl0EJbR0OwT0@MS,0";
const VDM_FIELDS: [&str; 6] = ["2", "1", "3", "A", "15MwkT1P37G?fl0EJbR0OwT0@MS", "0"];

// SPEC-0018 (group 10: TXT, ALR, ACK, PGRME, PGRMZ, PASHR).
const TXT: &str = "GNTXT,01,01,02,u-blox AG - www.u-blox.com";
const ALR: &str = "GPALR,123045.00,015,A,V,Depth alarm";
const ACK: &str = "GPACK,015";
// SPEC-0034 (DSC and DSE). The first and the Uniden sample are captures; see the spec's Sources.
const DSC: &str = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E";
const DSC_ACK: &str = "CDDSC,20,3381581370,00,21,26,1423108312,1902,,,B,E";
const DSE: &str = "CDDSE,1,1,A,3380400790,00,45894494";
const DSC_FIELDS: [&str; 11] = [
    "12",
    "3380400790",
    "12",
    "06",
    "00",
    "1423108312",
    "2019",
    "",
    "",
    "S",
    "E",
];
const DSE_FIELDS: [&str; 6] = ["1", "1", "A", "3380400790", "00", "45894494"];
const PGRME: &str = "PGRME,15.0,M,45.0,M,25.0,M";
const PGRMZ: &str = "PGRMZ,2282,f,3";
const PASHR: &str = "PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,0.101,0.113,0.267,1,0";
const TXT_FIELDS: [&str; 4] = ["01", "01", "02", "hello"];
const ALR_FIELDS: [&str; 5] = ["123045.00", "015", "A", "V", "Depth alarm"];
const ACK_FIELDS: [&str; 1] = ["015"];
const PGRME_FIELDS: [&str; 6] = ["15.0", "M", "45.0", "M", "25.0", "M"];
const PGRMM: &str = "PGRMM,WGS 84";
const PNKEP01: &str = "PNKEP,01,8.3,N,15.4,K";
const PNKEP02: &str = "PNKEP,02,344.4";
const PNKEP03: &str = "PNKEP,03,152.0,55.2,67.1";
const PRDID: &str = "PRDID,-10.37,2.34,230.34";
const PHTRO: &str = "PHTRO,10.37,P,2.50,T";
const PSKPDPT: &str = "PSKPDPT,0002.5,+00.0,0010,9,03,FWD";
const PSXN20: &str = "PSXN,20,0,1,2,0";
const PSXN23: &str = "PSXN,23,0.30,-0.97,298.57,0.13";
const PTNLAVR: &str = "PTNL,AVR,212405.20,+52.1531,Yaw,-0.0806,Tilt,1.5,Roll,12.575,3,1.4,16";
const PFECATT: &str = "PFEC,GPatt,298.5,+01.2,-03.4";
const PFECHVE: &str = "PFEC,GPhve,00.125,A";
const PGRMM_FIELDS: [&str; 1] = ["WGS 84"];
const PNKEP01_FIELDS: [&str; 5] = ["01", "8.3", "N", "15.4", "K"];
const PNKEP02_FIELDS: [&str; 2] = ["02", "344.4"];
const PNKEP03_FIELDS: [&str; 4] = ["03", "152.0", "55.2", "67.1"];
const PRDID_FIELDS: [&str; 3] = ["-10.37", "2.34", "230.34"];
const PHTRO_FIELDS: [&str; 4] = ["10.37", "P", "2.50", "T"];
const PSKPDPT_FIELDS: [&str; 6] = ["0002.5", "+00.0", "0010", "9", "03", "FWD"];
const PSXN20_FIELDS: [&str; 5] = ["20", "0", "1", "2", "0"];
const PSXN23_FIELDS: [&str; 5] = ["23", "0.30", "-0.97", "298.57", "0.13"];
const PTNLAVR_FIELDS: [&str; 12] = [
    "AVR",
    "212405.20",
    "+52.1531",
    "Yaw",
    "-0.0806",
    "Tilt",
    "1.5",
    "Roll",
    "12.575",
    "3",
    "1.4",
    "16",
];
const PFECATT_FIELDS: [&str; 4] = ["GPatt", "298.5", "+01.2", "-03.4"];
const PFECHVE_FIELDS: [&str; 3] = ["GPhve", "00.125", "A"];
const PGRMZ_FIELDS: [&str; 3] = ["2282", "f", "3"];
const PASHR_FIELDS: [&str; 11] = [
    "085335.000",
    "224.19",
    "T",
    "-01.26",
    "+00.83",
    "+00.00",
    "0.101",
    "0.113",
    "0.267",
    "1",
    "0",
];
// SPEC-0017 (group 9: XDR).
const XDR: &str = "HCXDR,A,171,D,PITCH,A,-37,D,ROLL,G,367,,MAGX,G,2420,,MAGY,G,-8984,,MAGZ";
const XDR_FIELDS: [&str; 20] = [
    "A", "171", "D", "PITCH", "A", "-37", "D", "ROLL", "G", "367", "", "MAGX", "G", "2420", "",
    "MAGY", "G", "-8984", "", "MAGZ",
];
const MDA_FIELDS: [&str; 20] = [
    "29.92", "I", "1.013", "B", "21.5", "C", "18.2", "C", "65", "", "14.3", "C", "270", "T", "265",
    "M", "12.0", "N", "6.2", "M",
];
const MTA_FIELDS: [&str; 2] = ["21.5", "C"];
const VWT_FIELDS: [&str; 8] = ["75.0", "R", "1.0", "N", "0.51", "M", "1.85", "K"];
/// The eight-field VLW of NMEA 3 and later.
const VLW_FIELDS: [&str; 8] = ["123.4", "N", "5.6", "N", "200.0", "N", "7.8", "N"];

/// A body from an address, a base field list and replacements by index.
fn body(address: &str, base: &[&str], edits: &[(usize, &str)]) -> String {
    let mut fields: Vec<&str> = base.to_vec();
    for &(index, value) in edits {
        fields[index] = value;
    }
    format!("{address},{}", fields.join(","))
}

/// The framed sentence for a body: `$`, the body, `*` and the correct checksum.
fn frame(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn parse_body(body: &str) -> Result<Sentence, ParseError> {
    parse(&frame(body))
}

fn rmc(body: &str) -> Rmc {
    match parse_body(body) {
        Ok(Sentence::Rmc(r)) => r,
        other => panic!("expected an RMC from {body}, got {other:?}"),
    }
}

fn rmc_data(r: &Rmc) -> &RmcData {
    match &r.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid RMC, got void"),
    }
}

fn gga(body: &str) -> Gga {
    match parse_body(body) {
        Ok(Sentence::Gga(g)) => g,
        other => panic!("expected a GGA from {body}, got {other:?}"),
    }
}

fn vtg(body: &str) -> Vtg {
    match parse_body(body) {
        Ok(Sentence::Vtg(v)) => v,
        other => panic!("expected a VTG from {body}, got {other:?}"),
    }
}

fn vtg_data(v: &Vtg) -> &VtgData {
    match &v.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid VTG, got void"),
    }
}

fn hdt(body: &str) -> Hdt {
    match parse_body(body) {
        Ok(Sentence::Hdt(h)) => h,
        other => panic!("expected an HDT from {body}, got {other:?}"),
    }
}

fn dpt(body: &str) -> Dpt {
    match parse_body(body) {
        Ok(Sentence::Dpt(d)) => d,
        other => panic!("expected a DPT from {body}, got {other:?}"),
    }
}

fn dbt(body: &str) -> Dbt {
    match parse_body(body) {
        Ok(Sentence::Dbt(d)) => d,
        other => panic!("expected a DBT from {body}, got {other:?}"),
    }
}

fn gll(body: &str) -> Gll {
    match parse_body(body) {
        Ok(Sentence::Gll(g)) => g,
        other => panic!("expected a GLL from {body}, got {other:?}"),
    }
}

fn gll_data(g: &Gll) -> &GllData {
    match &g.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid GLL, got void"),
    }
}

fn gns(body: &str) -> Gns {
    match parse_body(body) {
        Ok(Sentence::Gns(g)) => g,
        other => panic!("expected a GNS from {body}, got {other:?}"),
    }
}

fn gns_data(g: &Gns) -> &GnsData {
    match &g.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid GNS, got void"),
    }
}

fn zda(body: &str) -> Zda {
    match parse_body(body) {
        Ok(Sentence::Zda(z)) => z,
        other => panic!("expected a ZDA from {body}, got {other:?}"),
    }
}

fn hdg(body: &str) -> Hdg {
    match parse_body(body) {
        Ok(Sentence::Hdg(h)) => h,
        other => panic!("expected an HDG from {body}, got {other:?}"),
    }
}

fn hdm(body: &str) -> Hdm {
    match parse_body(body) {
        Ok(Sentence::Hdm(h)) => h,
        other => panic!("expected an HDM from {body}, got {other:?}"),
    }
}

fn ths(body: &str) -> Ths {
    match parse_body(body) {
        Ok(Sentence::Ths(t)) => t,
        other => panic!("expected a THS from {body}, got {other:?}"),
    }
}

fn ths_data(t: &Ths) -> &ThsData {
    match &t.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid THS, got void"),
    }
}

const KN: f64 = 1852.0 / 3600.0;
const FOOT: f64 = 0.3048;
const FATHOM: f64 = 1.8288;

fn assert_close(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: got {actual}, expected {expected} (tolerance {tolerance})"
    );
}

fn assert_angle_deg(actual: Option<Angle>, expected_degrees: f64, what: &str) {
    let angle = actual.unwrap_or_else(|| panic!("{what} is absent"));
    assert_close(angle.radians(), expected_degrees.to_radians(), 1e-12, what);
}

fn assert_position(actual: Option<Position>, latitude: f64, longitude: f64) {
    let p = actual.expect("position is absent");
    assert_close(p.latitude_degrees(), latitude, 1e-9, "latitude");
    assert_close(p.longitude_degrees(), longitude, 1e-9, "longitude");
}

// --- Criterion 1 ------------------------------------------------------------------------------

#[test]
fn rmc_example() {
    let r = rmc(RMC);
    assert_eq!(r.talker.as_str(), "GP");
    assert_eq!(
        r.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_eq!(
        r.date,
        Some(Date {
            year: 1994,
            month: 3,
            day: 23
        })
    );
    let data = rmc_data(&r);
    assert_position(data.position, 48.1173, 11.516_666_666_666_7);
    assert_close(
        data.speed_over_ground.expect("speed"),
        22.4 * 1852.0 / 3600.0,
        1e-9,
        "speed",
    );
    assert_close(
        data.speed_over_ground.expect("speed"),
        11.5236,
        5e-5,
        "speed against the spec's rounded value",
    );
    assert_angle_deg(data.course_over_ground, 84.4, "course");
    assert_angle_deg(data.magnetic_variation, -3.1, "variation, west is negative");
}

#[test]
fn rmc_variation_east_is_positive() {
    let b = body("GPRMC", &RMC_FIELDS, &[(9, "003.1"), (10, "E")]);
    assert_angle_deg(rmc_data(&rmc(&b)).magnetic_variation, 3.1, "variation");
}

#[test]
fn one_knot_is_exactly_1852_over_3600_metres_per_second() {
    let b = body("GPRMC", &RMC_FIELDS, &[(6, "1.0")]);
    assert_close(
        rmc_data(&rmc(&b)).speed_over_ground.expect("speed"),
        KN,
        1e-15,
        "1 kn",
    );
}

// --- Criterion 2 ------------------------------------------------------------------------------

#[test]
fn rmc_void_carries_no_values() {
    // Void with plausible values, with empty fields and with garbage in the value fields.
    let cases = [
        body("GPRMC", &RMC_FIELDS, &[(1, "V")]),
        "GPRMC,123519,V,,,,,,,230394,,".to_string(),
        body(
            "GPRMC",
            &RMC_FIELDS,
            &[(1, "V"), (2, "abc"), (3, "X"), (6, "nan"), (7, "999")],
        ),
    ];
    for b in &cases {
        let r = rmc(b);
        assert_eq!(r.status, Validity::Void, "{b}");
        // The time and date of a void sentence are kept.
        assert_eq!(
            r.time,
            Some(UtcTime {
                hour: 12,
                minute: 35,
                second: 19.0
            }),
            "{b}"
        );
        assert_eq!(
            r.date,
            Some(Date {
                year: 1994,
                month: 3,
                day: 23
            }),
            "{b}"
        );
    }
}

// --- Criterion 3 ------------------------------------------------------------------------------

fn position_of(lat: &str, ns: &str, lon: &str, ew: &str) -> Result<Option<Position>, ParseError> {
    let b = body(
        "GPRMC",
        &RMC_FIELDS,
        &[(2, lat), (3, ns), (4, lon), (5, ew)],
    );
    match parse_body(&b)? {
        Sentence::Rmc(r) => match r.status {
            Validity::Valid(data) => Ok(data.position),
            Validity::Void => panic!("unexpected void for {b}"),
        },
        other => panic!("expected an RMC from {b}, got {other:?}"),
    }
}

#[test]
fn position_signs_and_precision() {
    let cases = [
        (
            "4807.038",
            "N",
            "01131.000",
            "E",
            48.1173,
            11.516_666_666_666_7,
        ),
        ("3351.000", "S", "15112.000", "E", -33.85, 151.2),
        ("4000.000", "N", "07500.000", "W", 40.0, -75.0),
        (
            "3351.000",
            "S",
            "07030.250",
            "W",
            -33.85,
            -70.504_166_666_666_7,
        ),
        ("0000.000", "N", "00000.000", "E", 0.0, 0.0),
        ("9000.000", "N", "18000.000", "E", 90.0, 180.0),
        ("9000.000", "S", "18000.000", "W", -90.0, 180.0),
    ];
    for (lat, ns, lon, ew, expected_lat, expected_lon) in cases {
        let p = position_of(lat, ns, lon, ew).unwrap_or_else(|e| panic!("{lat} {lon}: {e:?}"));
        assert_position(p, expected_lat, expected_lon);
    }
}

#[test]
fn position_rejects_bad_minutes_range_and_hemisphere() {
    let lat = Field::Latitude;
    let lon = Field::Longitude;
    let cases: [(&str, &str, &str, &str, ParseError); 14] = [
        // Minutes of 60 or more.
        (
            "4860.000",
            "N",
            "01131.000",
            "E",
            ParseError::OutOfRange(lat),
        ),
        (
            "4807.038",
            "N",
            "01160.000",
            "E",
            ParseError::OutOfRange(lon),
        ),
        // Beyond the poles and the antimeridian.
        (
            "9000.001",
            "N",
            "01131.000",
            "E",
            ParseError::OutOfRange(lat),
        ),
        (
            "9100.000",
            "S",
            "01131.000",
            "E",
            ParseError::OutOfRange(lat),
        ),
        (
            "4807.038",
            "N",
            "18000.001",
            "E",
            ParseError::OutOfRange(lon),
        ),
        (
            "4807.038",
            "N",
            "19000.000",
            "W",
            ParseError::OutOfRange(lon),
        ),
        // Missing or unknown hemisphere letters, including one from the wrong axis.
        (
            "4807.038",
            "",
            "01131.000",
            "E",
            ParseError::InvalidHemisphere(lat),
        ),
        (
            "4807.038",
            "X",
            "01131.000",
            "E",
            ParseError::InvalidHemisphere(lat),
        ),
        (
            "4807.038",
            "E",
            "01131.000",
            "E",
            ParseError::InvalidHemisphere(lat),
        ),
        (
            "4807.038",
            "N",
            "01131.000",
            "",
            ParseError::InvalidHemisphere(lon),
        ),
        (
            "4807.038",
            "N",
            "01131.000",
            "N",
            ParseError::InvalidHemisphere(lon),
        ),
        // Not a number.
        (
            "48o7.038",
            "N",
            "01131.000",
            "E",
            ParseError::InvalidNumber(lat),
        ),
        ("4807.038", "N", "abc", "E", ParseError::InvalidNumber(lon)),
        (
            "4807.0.38",
            "N",
            "01131.000",
            "E",
            ParseError::InvalidNumber(lat),
        ),
    ];
    for (la, ns, lo, ew, expected) in cases {
        assert_eq!(
            position_of(la, ns, lo, ew),
            Err(expected),
            "{la},{ns},{lo},{ew}"
        );
    }
}

proptest! {
    /// Every valid latitude and longitude in degrees and minutes decodes to within 1e-9 degrees,
    /// with the sign from the hemisphere letter.
    #[test]
    fn position_round_trip(
        lat_deg in 0u32..90,
        lat_min in 0u32..60,
        lat_milli in 0u32..1000,
        lon_deg in 0u32..180,
        lon_min in 0u32..60,
        lon_milli in 0u32..1000,
        south in any::<bool>(),
        west in any::<bool>(),
    ) {
        let lat_field = format!("{lat_deg:02}{lat_min:02}.{lat_milli:03}");
        let lon_field = format!("{lon_deg:03}{lon_min:02}.{lon_milli:03}");
        let mut expected_lat = f64::from(lat_deg) + (f64::from(lat_min) + f64::from(lat_milli) / 1000.0) / 60.0;
        let mut expected_lon = f64::from(lon_deg) + (f64::from(lon_min) + f64::from(lon_milli) / 1000.0) / 60.0;
        if south { expected_lat = -expected_lat; }
        if west { expected_lon = -expected_lon; }
        let parsed = position_of(&lat_field, if south { "S" } else { "N" }, &lon_field, if west { "W" } else { "E" });
        let p = parsed.map_err(|e| TestCaseError::fail(format!("{e:?}")))?
            .ok_or_else(|| TestCaseError::fail("position absent"))?;
        prop_assert!((p.latitude_degrees() - expected_lat).abs() <= 1e-9);
        prop_assert!((p.longitude_degrees() - expected_lon).abs() <= 1e-9);
    }

    /// Minutes from 60 to 99 are always rejected, never carried into the degrees.
    #[test]
    fn position_rejects_minutes_of_60_or_more(
        deg in 0u32..89,
        minutes in 60u32..100,
        milli in 0u32..1000,
    ) {
        let lat = format!("{deg:02}{minutes:02}.{milli:03}");
        prop_assert_eq!(
            position_of(&lat, "N", "01131.000", "E"),
            Err(ParseError::OutOfRange(Field::Latitude))
        );
        let lon = format!("{deg:03}{minutes:02}.{milli:03}");
        prop_assert_eq!(
            position_of("4807.038", "N", &lon, "E"),
            Err(ParseError::OutOfRange(Field::Longitude))
        );
    }
}

// --- Criterion 4 ------------------------------------------------------------------------------

#[test]
fn empty_fields_are_absent_not_zero() {
    // RMC: each empty field is absent while the others keep their values.
    let b = body("GPRMC", &RMC_FIELDS, &[(7, "")]);
    let data = rmc(&b);
    let data = rmc_data(&data);
    assert_eq!(
        data.course_over_ground, None,
        "an empty course is not north"
    );
    assert!(data.speed_over_ground.is_some());

    let b = body("GPRMC", &RMC_FIELDS, &[(6, "")]);
    let data = rmc(&b);
    let data = rmc_data(&data);
    assert_eq!(
        data.speed_over_ground, None,
        "an empty speed is not stationary"
    );
    assert!(data.course_over_ground.is_some());

    // Any empty position field makes the position absent.
    for edits in [
        vec![(2, "")],
        vec![(4, "")],
        vec![(2, ""), (3, "")],
        vec![(4, ""), (5, "")],
        vec![(2, ""), (3, ""), (4, ""), (5, "")],
    ] {
        let b = body("GPRMC", &RMC_FIELDS, &edits);
        assert_eq!(rmc_data(&rmc(&b)).position, None, "{edits:?}");
    }

    // A value without a hemisphere is an error (criterion 3), not an absent position.
    assert_eq!(
        position_of("4807.038", "", "01131.000", "E"),
        Err(ParseError::InvalidHemisphere(Field::Latitude))
    );

    // Everything empty after a valid status.
    let all_empty = rmc("GPRMC,,A,,,,,,,,,");
    assert_eq!(all_empty.time, None);
    assert_eq!(all_empty.date, None);
    let data = rmc_data(&all_empty);
    assert_eq!(data.position, None);
    assert_eq!(data.speed_over_ground, None);
    assert_eq!(data.course_over_ground, None);
    assert_eq!(data.magnetic_variation, None);

    // GGA.
    let g = gga(&body(
        "GPGGA",
        &GGA_FIELDS,
        &[
            (0, ""),
            (5, ""),
            (6, ""),
            (7, ""),
            (8, ""),
            (9, ""),
            (10, ""),
            (11, ""),
        ],
    ));
    assert_eq!(g.time, None);
    assert_eq!(g.quality, None, "an empty quality is not 'no fix'");
    assert_eq!(
        g.satellites, None,
        "empty satellites is not zero satellites"
    );
    assert_eq!(g.hdop, None);
    assert_eq!(g.altitude, None);
    assert_eq!(g.geoid_separation, None);

    // VTG.
    let v = vtg(&body(
        "GPVTG",
        &VTG_FIELDS,
        &[(0, ""), (2, ""), (4, ""), (6, "")],
    ));
    let data = vtg_data(&v);
    assert_eq!(data.course_true, None);
    assert_eq!(data.course_magnetic, None);
    assert_eq!(data.speed_over_ground, None);

    // HDT, DPT, DBT.
    assert_eq!(
        hdt("HEHDT,,T").heading,
        None,
        "an empty heading is not north"
    );
    let d = dpt("SDDPT,,");
    assert_eq!(
        (d.depth, d.offset),
        (None, None),
        "empty depth is not zero depth"
    );
    assert_eq!(dbt("SDDBT,,f,,M,,F").depth, None);
}

// --- Criterion 5 ------------------------------------------------------------------------------

#[test]
fn gga_quality_and_units() {
    let g = gga(GGA);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!(
        g.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_position(g.position, 48.1173, 11.516_666_666_666_7);
    assert_eq!(g.quality, Some(FixQuality::Gps));
    assert_eq!(g.satellites, Some(8));
    assert_close(g.hdop.expect("hdop"), 0.9, 1e-12, "hdop");
    assert_close(g.altitude.expect("altitude"), 545.4, 1e-12, "altitude");
    assert_close(
        g.geoid_separation.expect("geoid"),
        46.9,
        1e-12,
        "geoid separation",
    );

    let qualities = [
        ("1", FixQuality::Gps),
        ("2", FixQuality::Differential),
        ("4", FixQuality::RtkFixed),
        ("5", FixQuality::RtkFloat),
        ("6", FixQuality::Estimated),
        ("7", FixQuality::Manual),
        ("8", FixQuality::Simulation),
        ("3", FixQuality::Other(3)),
        ("9", FixQuality::Other(9)),
        ("42", FixQuality::Other(42)),
    ];
    for (field, expected) in qualities {
        let g = gga(&body("GPGGA", &GGA_FIELDS, &[(5, field)]));
        assert_eq!(g.quality, Some(expected), "quality {field}");
        assert!(g.position.is_some(), "quality {field} keeps the position");
    }

    // Units: metres only.
    let cases = [
        (9, "F", ParseError::InvalidUnit(Field::Altitude)),
        (9, "", ParseError::InvalidUnit(Field::Altitude)),
        (11, "X", ParseError::InvalidUnit(Field::GeoidSeparation)),
        (11, "", ParseError::InvalidUnit(Field::GeoidSeparation)),
    ];
    for (index, unit, expected) in cases {
        let b = body("GPGGA", &GGA_FIELDS, &[(index, unit)]);
        assert_eq!(parse_body(&b), Err(expected), "{b}");
    }

    // Not numbers.
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(5, "x")])),
        Err(ParseError::InvalidNumber(Field::Quality))
    );
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(6, "x")])),
        Err(ParseError::InvalidNumber(Field::Satellites))
    );
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(7, "x")])),
        Err(ParseError::InvalidNumber(Field::Hdop))
    );
}

#[test]
fn gga_no_fix_has_no_position() {
    let g = gga(&body("GPGGA", &GGA_FIELDS, &[(5, "0")]));
    assert_eq!(g.quality, Some(FixQuality::NoFix));
    assert_eq!(
        g.position, None,
        "quality 0 hides a position that is in the fields"
    );

    // And with the position fields empty, as many receivers send them.
    let g = gga("GPGGA,123519,,,,,0,00,,,M,,M,,");
    assert_eq!(g.quality, Some(FixQuality::NoFix));
    assert_eq!(g.position, None);
}

// --- Criterion 6 ------------------------------------------------------------------------------

#[test]
fn vtg_speed_source_and_consistency() {
    let v = vtg(VTG);
    assert_eq!(v.talker.as_str(), "GP");
    let data = vtg_data(&v);
    assert_angle_deg(data.course_true, 54.7, "true course");
    assert_angle_deg(data.course_magnetic, 34.4, "magnetic course");
    // Knots win when both are present: 5.5 kn, not 10.2 km/h (which is 2.8333 m/s).
    assert_close(
        data.speed_over_ground.expect("speed"),
        5.5 * KN,
        1e-12,
        "speed from knots",
    );

    // Knots only.
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(6, "")]));
    assert_close(
        vtg_data(&v).speed_over_ground.expect("speed"),
        5.5 * KN,
        1e-12,
        "knots only",
    );

    // Km/h only: 1 km/h is exactly 1/3.6 m/s.
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(4, "")]));
    assert_close(
        vtg_data(&v).speed_over_ground.expect("speed"),
        10.2 / 3.6,
        1e-12,
        "km/h only",
    );
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(4, ""), (6, "3.6")]));
    assert_close(
        vtg_data(&v).speed_over_ground.expect("speed"),
        1.0,
        1e-12,
        "3.6 km/h",
    );

    // Consistency: 5.0 kn is 9.26 km/h; 0.1 kn is 0.1852 km/h.
    let within = body("GPVTG", &VTG_FIELDS, &[(4, "005.0"), (6, "009.4")]);
    assert_close(
        vtg_data(&vtg(&within)).speed_over_ground.expect("speed"),
        5.0 * KN,
        1e-12,
        "within 0.1 kn",
    );
    let beyond = body("GPVTG", &VTG_FIELDS, &[(4, "005.0"), (6, "009.5")]);
    assert_eq!(parse_body(&beyond), Err(ParseError::InconsistentSpeed));
    let far = body("GPVTG", &VTG_FIELDS, &[(4, "005.5"), (6, "020.0")]);
    assert_eq!(parse_body(&far), Err(ParseError::InconsistentSpeed));
}

#[test]
fn vtg_mode_n_is_void() {
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, "N")]));
    assert_eq!(
        v.status,
        Validity::Void,
        "mode N is data not valid, whatever the fields hold"
    );

    // SPEC-0008: a mode that says the data is good is valid and kept; `E`, `M`, `S` and any letter
    // that is not a mode are void too (they were valid before this spec).
    for mode in ["E", "M", "S", "X", "AA"] {
        let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, mode)]));
        assert_eq!(v.status, Validity::Void, "mode {mode}");
    }
    for (mode, expected) in [
        ("A", PositionMode::Autonomous),
        ("D", PositionMode::Differential),
    ] {
        let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, mode)]));
        assert_eq!(vtg_data(&v).mode, Some(expected), "mode {mode}");
    }
    // No mode field at all (before NMEA 2.3) is valid, with the mode absent.
    let eight_fields = VTG.rsplit_once(',').expect("a comma").0;
    assert_eq!(vtg_data(&vtg(eight_fields)).mode, None);
}

// --- Criterion 7 ------------------------------------------------------------------------------

#[test]
fn hdt_range_and_360() {
    let h = hdt(HDT);
    assert_eq!(h.talker.as_str(), "HE");
    assert_angle_deg(h.heading, 274.07, "heading");

    assert_eq!(hdt("HEHDT,0.0,T").heading.map(Angle::radians), Some(0.0));
    assert_eq!(
        hdt("HEHDT,360.0,T").heading.map(Angle::radians),
        Some(0.0),
        "360.0 is normalised to 0"
    );
    let almost = hdt("HEHDT,359.99,T").heading.expect("heading").radians();
    assert!((0.0..TAU).contains(&almost), "{almost}");
    assert_close(almost, 359.99_f64.to_radians(), 1e-12, "359.99");

    assert_eq!(
        parse_body("HEHDT,361.0,T"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
}

proptest! {
    #[test]
    fn hdt_is_always_in_zero_to_tau(tenths in 0u32..=3600) {
        let text = format!("{:.1}", f64::from(tenths) / 10.0);
        let h = hdt(&format!("HEHDT,{text},T"));
        let radians = h.heading.expect("heading").radians();
        prop_assert!((0.0..TAU).contains(&radians), "{text} gave {radians}");
    }
}

// --- Criterion 8 ------------------------------------------------------------------------------

#[test]
fn dpt_offset() {
    let d = dpt(DPT);
    assert_eq!(d.talker.as_str(), "SD");
    assert_close(d.depth.expect("depth"), 10.5, 1e-12, "depth");
    assert_close(d.offset.expect("offset"), 0.5, 1e-12, "offset");

    // A negative offset (transducer to keel) is legal and kept as sent.
    let d = dpt("SDDPT,10.5,-0.8");
    assert_close(d.offset.expect("offset"), -0.8, 1e-12, "negative offset");

    // The maximum-range field of newer versions is ignored.
    assert_eq!(dpt("SDDPT,10.5,0.5,100"), dpt(DPT));
}

#[test]
fn dbt_unit_preference() {
    // Metres win over feet and fathoms, even when they disagree.
    let d = dbt("SDDBT,34.4,f,10.0,M,5.7,F");
    assert_eq!(d.talker.as_str(), "SD");
    assert_close(d.depth.expect("depth"), 10.0, 1e-12, "metres");

    // Feet when there are no metres; fathoms when there are neither.
    assert_close(
        dbt("SDDBT,34.4,f,,M,5.7,F").depth.expect("depth"),
        34.4 * FOOT,
        1e-12,
        "feet",
    );
    assert_close(
        dbt("SDDBT,,f,,M,5.7,F").depth.expect("depth"),
        5.7 * FATHOM,
        1e-12,
        "fathoms",
    );
    assert_close(
        dbt("SDDBT,10.0,f,,M,,F").depth.expect("depth"),
        3.048,
        1e-12,
        "10 ft",
    );
    assert_close(
        dbt("SDDBT,,f,,M,1.0,F").depth.expect("depth"),
        1.8288,
        1e-12,
        "1 fathom",
    );
}

#[test]
fn negative_depth_rejected() {
    let depth = ParseError::OutOfRange(Field::Depth);
    assert_eq!(parse_body("SDDPT,-1.0,0.5"), Err(depth));
    assert_eq!(parse_body("SDDBT,,f,-1.0,M,,F"), Err(depth));
    assert_eq!(parse_body("SDDBT,-3.0,f,,M,,F"), Err(depth));
    assert_eq!(parse_body("SDDBT,,f,,M,-1.0,F"), Err(depth));
    // Zero is a depth.
    assert_eq!(dpt("SDDPT,0.0,0.5").depth, Some(0.0));
}

// --- Criterion 9 ------------------------------------------------------------------------------

#[test]
fn out_of_range_and_non_finite_numbers_rejected() {
    let out = |f| Err(ParseError::OutOfRange(f));
    let bad = |f| Err(ParseError::InvalidNumber(f));

    // Below zero speed, course or heading outside [0, 360].
    assert_eq!(
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(6, "-1.0")])),
        out(Field::Speed)
    );
    assert_eq!(
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, "360.5")])),
        out(Field::Course)
    );
    assert_eq!(
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, "-0.1")])),
        out(Field::Course)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(0, "400.0")])),
        out(Field::Course)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(2, "-5.0")])),
        out(Field::MagneticCourse)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(4, "-5.0"), (6, "")])),
        out(Field::Speed)
    );
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(4, ""), (6, "-5.0")])),
        out(Field::Speed)
    );
    assert_eq!(parse_body("HEHDT,-1.0,T"), out(Field::Heading));

    // 360.0 is inside [0, 360].
    assert!(parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, "360.0")])).is_ok());

    // Non-finite numbers and exponents, in every kind of numeric field.
    for text in [
        "nan", "NaN", "inf", "-inf", "+inf", "infinity", "Infinity", "1e3", "1E3", "1.5e-3", "2e0",
    ] {
        assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(6, text)])),
            bad(Field::Speed),
            "speed {text}"
        );
        assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, text)])),
            bad(Field::Course),
            "course {text}"
        );
        assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(2, text)])),
            bad(Field::Latitude),
            "latitude {text}"
        );
        assert_eq!(
            parse_body(&format!("HEHDT,{text},T")),
            bad(Field::Heading),
            "heading {text}"
        );
        assert_eq!(
            parse_body(&format!("SDDPT,{text},0.5")),
            bad(Field::Depth),
            "depth {text}"
        );
        assert_eq!(
            parse_body(&body("GPGGA", &GGA_FIELDS, &[(8, text)])),
            bad(Field::Altitude),
            "altitude {text}"
        );
    }
}

proptest! {
    /// A negative speed is never clamped to zero, in RMC or VTG.
    #[test]
    fn negative_speed_is_rejected(speed in -1000.0f64..-0.001) {
        let text = format!("{speed:.3}");
        prop_assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(6, &text)])),
            Err(ParseError::OutOfRange(Field::Speed))
        );
        prop_assert_eq!(
            parse_body(&body("GPVTG", &VTG_FIELDS, &[(4, &text), (6, "")])),
            Err(ParseError::OutOfRange(Field::Speed))
        );
    }

    /// A course or heading above 360 is never wrapped back into range.
    #[test]
    fn course_and_heading_above_360_are_rejected(degrees in 360.001f64..100_000.0) {
        let text = format!("{degrees:.3}");
        prop_assert_eq!(
            parse_body(&body("GPRMC", &RMC_FIELDS, &[(7, &text)])),
            Err(ParseError::OutOfRange(Field::Course))
        );
        prop_assert_eq!(
            parse_body(&format!("HEHDT,{text},T")),
            Err(ParseError::OutOfRange(Field::Heading))
        );
    }
}

// --- Criterion 10 -----------------------------------------------------------------------------

#[test]
fn unsupported_and_proprietary_sentences() {
    let unsupported = |talker: &str, sentence_type: &str| {
        Ok(Sentence::Unsupported(Unsupported {
            talker: talker.to_string(),
            sentence_type: sentence_type.to_string(),
        }))
    };

    // A standard sentence that is not in the table, whatever its fields hold.
    // (GSV was the example until SPEC-0016 made it supported, then GRS until SPEC-0060, then DTM until
    // SPEC-0118 and ALM until SPEC-0121; ASD stands in: no public source for it has been read.)
    assert_eq!(parse_body("GPASD,1,2,3"), unsupported("GP", "ASD"));
    // (XDR was the example until SPEC-0017 made it supported, then VPW until SPEC-0120; AKD stands
    // in: no public source for it has been read.)
    assert_eq!(parse_body("IIAKD,garbage,,,"), unsupported("II", "AKD"));
    // A sentence whose type only starts like a supported one (RMB became supported in SPEC-0013,
    // so the example moves to RMX).
    assert_eq!(
        parse_body("GPRMX,A,0.66,L,003,004,"),
        unsupported("GP", "RMX")
    );

    // An encapsulated sentence. (VDM was the example until SPEC-0019 made it supported; ABM, the
    // addressed binary message, stands in, Decision 7 of SPEC-0019.)
    assert_eq!(
        parse("!AIABM,1,1,0,123456789,0,0,A,Hi,0*3B"),
        unsupported("AI", "ABM")
    );

    // A proprietary sentence: the talker is `P`, the type is the rest of the address. (PGRMZ was
    // the example until SPEC-0018 made it supported; PGRMM stood in, then PGRMF (SPEC-0125), Decision 7.)
    assert_eq!(parse_body("PGRMF,1"), unsupported("P", "GRMF"));

    // The accessors report the same for an unsupported sentence.
    let s = parse_body("GPASD,1,1,15").expect("unsupported, not an error");
    assert_eq!((s.talker(), s.sentence_type()), ("GP", "ASD"));
}

#[test]
fn framing_errors_pass_through_unchanged() {
    let bad_checksum = format!("{}*00", &frame(RMC)[..frame(RMC).len() - 3]);
    assert_eq!(
        parse(&bad_checksum),
        Err(ParseError::Sentence(SentenceError::ChecksumMismatch {
            computed: checksum(RMC),
            transmitted: 0
        }))
    );
    assert_eq!(
        parse(RMC),
        Err(ParseError::Sentence(SentenceError::MissingStart))
    );
    // Also for a type the decoder does not support: the checksum is checked first.
    let unsupported_bad = "$GPDTM,W84,,0.0,N,0.0,E,0.0,W84*00";
    assert!(matches!(
        parse(unsupported_bad),
        Err(ParseError::Sentence(SentenceError::ChecksumMismatch { .. }))
    ));
}

#[test]
fn short_addresses_are_rejected() {
    for b in ["", "G", "GP", "GPRM"] {
        assert_eq!(parse_body(b), Err(ParseError::InvalidAddress), "{b:?}");
    }
}

// --- Criterion 11 -----------------------------------------------------------------------------

fn with_talker(sentence: &Sentence, talker: Talker) -> Sentence {
    let mut s = sentence.clone();
    match &mut s {
        Sentence::Rmc(x) => x.talker = talker,
        Sentence::Gga(x) => x.talker = talker,
        Sentence::Vtg(x) => x.talker = talker,
        Sentence::Hdt(x) => x.talker = talker,
        Sentence::Dpt(x) => x.talker = talker,
        Sentence::Dbt(x) => x.talker = talker,
        Sentence::Gll(x) => x.talker = talker,
        Sentence::Gns(x) => x.talker = talker,
        Sentence::Zda(x) => x.talker = talker,
        Sentence::Hdg(x) => x.talker = talker,
        Sentence::Hdm(x) => x.talker = talker,
        Sentence::Ths(x) => x.talker = talker,
        Sentence::Mwv(x) => x.talker = talker,
        Sentence::Mwd(x) => x.talker = talker,
        Sentence::Vwr(x) => x.talker = talker,
        Sentence::Mtw(x) => x.talker = talker,
        Sentence::Vhw(x) => x.talker = talker,
        Sentence::Rot(x) => x.talker = talker,
        Sentence::Rsa(x) => x.talker = talker,
        Sentence::Rpm(x) => x.talker = talker,
        Sentence::Vlw(x) => x.talker = talker,
        Sentence::Dbk(x) => x.talker = talker,
        Sentence::Dbs(x) => x.talker = talker,
        Sentence::Gsa(x) => x.talker = talker,
        Sentence::Gst(x) => x.talker = talker,
        Sentence::Gbs(x) => x.talker = talker,
        Sentence::Grs(x) => x.talker = talker,
        Sentence::Osd(x) => x.talker = talker,
        Sentence::Dtm(x) => x.talker = talker,
        Sentence::Vbw(x) => x.talker = talker,
        Sentence::Ttm(x) => x.talker = talker,
        Sentence::Tll(x) => x.talker = talker,
        Sentence::Tlb(x) => x.talker = talker,
        Sentence::Hsc(x) => x.talker = talker,
        Sentence::Vpw(x) => x.talker = talker,
        Sentence::Rsd(x) => x.talker = talker,
        Sentence::Msk(x) => x.talker = talker,
        Sentence::Mss(x) => x.talker = talker,
        Sentence::Alm(x) => x.talker = talker,
        Sentence::Stn(x) => x.talker = talker,
        Sentence::Fsi(x) => x.talker = talker,
        Sentence::Sfi(x) => x.talker = talker,
        Sentence::Apa(x) => x.talker = talker,
        Sentence::Bec(x) => x.talker = talker,
        Sentence::Xtr(x) => x.talker = talker,
        Sentence::Zfo(x) => x.talker = talker,
        Sentence::Gtd(x) => x.talker = talker,
        Sentence::Rma(x) => x.talker = talker,
        Sentence::Trf(x) => x.talker = talker,
        Sentence::Hfb(x) => x.talker = talker,
        Sentence::Its(x) => x.talker = talker,
        Sentence::Tds(x) => x.talker = talker,
        Sentence::Tfi(x) => x.talker = talker,
        Sentence::Tpc(x) => x.talker = talker,
        Sentence::Tpr(x) => x.talker = talker,
        Sentence::Tpt(x) => x.talker = talker,
        Sentence::Glc(x) => x.talker = talker,
        Sentence::Lcd(x) => x.talker = talker,
        Sentence::Oln(x) => x.talker = talker,
        Sentence::Dcn(x) => x.talker = talker,
        Sentence::Gxa(x) => x.talker = talker,
        Sentence::Alf(x) => x.talker = talker,
        Sentence::Alc(x) => x.talker = talker,
        Sentence::Arc(x) => x.talker = talker,
        Sentence::Acn(x) => x.talker = talker,
        Sentence::Ala(x) => x.talker = talker,
        Sentence::Apb(x) => x.talker = talker,
        Sentence::Bod(x) => x.talker = talker,
        Sentence::Bwc(x) => x.talker = talker,
        Sentence::Bwr(x) => x.talker = talker,
        Sentence::Rmb(x) => x.talker = talker,
        Sentence::Wpl(x) => x.talker = talker,
        Sentence::Xte(x) => x.talker = talker,
        Sentence::Wcv(x) => x.talker = talker,
        Sentence::Ztg(x) => x.talker = talker,
        Sentence::Aam(x) => x.talker = talker,
        Sentence::Mda(x) => x.talker = talker,
        Sentence::Mta(x) => x.talker = talker,
        Sentence::Vwt(x) => x.talker = talker,
        Sentence::Bww(x) => x.talker = talker,
        Sentence::Wnc(x) => x.talker = talker,
        Sentence::Vdr(x) => x.talker = talker,
        Sentence::Wdc(x) => x.talker = talker,
        Sentence::Wdr(x) => x.talker = talker,
        Sentence::Wfm(x) => x.talker = talker,
        Sentence::Gsv(x) => x.talker = talker,
        Sentence::Rte(x) => x.talker = talker,
        Sentence::R00(x) => x.talker = talker,
        Sentence::Xdr(x) => x.talker = talker,
        Sentence::Txt(x) => x.talker = talker,
        Sentence::Alr(x) => x.talker = talker,
        Sentence::Ack(x) => x.talker = talker,
        Sentence::Dsc(x) => x.talker = talker,
        Sentence::Dse(x) => x.talker = talker,
        Sentence::Vdm(x) => x.talker = talker,
        Sentence::Pgrme(_)
        | Sentence::Pgrmz(_)
        | Sentence::Pashr(_)
        | Sentence::Pgrmm(_)
        | Sentence::SeaTalk(_)
        | Sentence::Pnkep01(_)
        | Sentence::Pnkep02(_)
        | Sentence::Pnkep03(_)
        | Sentence::Prdid(_)
        | Sentence::Phtro(_)
        | Sentence::Pskpdpt(_)
        | Sentence::Psxn20(_)
        | Sentence::Psxn23(_)
        | Sentence::Ptnlavr(_)
        | Sentence::Pfecatt(_)
        | Sentence::Pfechve(_) => {
            panic!("proprietary sentences have no Talker")
        }
        Sentence::Unsupported(_) => panic!("only supported sentences have a Talker"),
    }
    s
}

#[test]
fn talker_independent() {
    let samples = [
        RMC, RMC_FULL, GGA, VTG, HDT, DPT, DBT, GLL, GNS, ZDA, HDG, HDM, THS, MWV, MWD, VWR, MTW,
        VHW, ROT, RSA, RPM, VLW, VLW_FULL, DBK, DBS, GSA, GSA_SYSTEM, GST, GBS, GBS_SYSTEM, GRS,
        GRS_SYSTEM, OSD, APB, BOD, BWC, BWR, RMB, WPL, XTE, WCV, ZTG, AAM, MDA, MTA, VWT, BWW, WNC,
        DTM, DTM_SHORT, VBW, VBW_FULL, TTM, TLL, TLB, VDR, WDC, WDR, WFM, GSV, GSV_LAST, RTE, R00,
        XDR, TXT, ALR, ACK, DSC, DSC_ACK, DSE, VDM, VDO,
    ];
    for sample in samples {
        let reference = parse_body(sample).expect("the reference sentence decodes");
        let address_len = sample.find(',').expect("a comma");
        let rest = &sample[address_len - 3..];
        // Every two-letter upper-case talker that is not the proprietary prefix.
        for first in 'A'..='Z' {
            if first == 'P' {
                continue;
            }
            for second in 'A'..='Z' {
                let talker_text = format!("{first}{second}");
                let parsed = parse_body(&format!("{talker_text}{rest}"))
                    .unwrap_or_else(|e| panic!("{talker_text}{rest}: {e:?}"));
                assert_eq!(parsed.talker(), talker_text);
                assert_eq!(parsed.sentence_type(), &rest[..3]);
                let talker = Talker([first as u8, second as u8]);
                assert_eq!(
                    parsed,
                    with_talker(&reference, talker),
                    "{talker_text}{rest}"
                );
            }
        }
    }
}

// --- Criterion 12 -----------------------------------------------------------------------------

/// Accepted field counts per sentence type: (address, base fields, minimum, maximum).
fn field_count_cases() -> Vec<(&'static str, Vec<&'static str>, usize, usize)> {
    vec![
        ("GPRMC", RMC_FULL_FIELDS.to_vec(), 11, 13),
        ("GPGGA", GGA_FIELDS.to_vec(), 13, 15),
        ("GPVTG", VTG_FIELDS.to_vec(), 8, 9),
        ("HEHDT", HDT_FIELDS.to_vec(), 2, 2),
        ("SDDPT", DPT_FIELDS.to_vec(), 2, 3),
        ("SDDBT", DBT_FIELDS.to_vec(), 6, 6),
        ("GPGLL", GLL_FIELDS.to_vec(), 6, 7),
        ("GNGNS", GNS_FIELDS.to_vec(), 12, 13),
        ("GPZDA", ZDA_FIELDS.to_vec(), 6, 6),
        ("HCHDG", HDG_FIELDS.to_vec(), 5, 5),
        ("HCHDM", HDM_FIELDS.to_vec(), 2, 2),
        ("GPTHS", THS_FIELDS.to_vec(), 2, 2),
        ("WIMWV", MWV_FIELDS.to_vec(), 5, 5),
        ("IIMWD", MWD_FIELDS.to_vec(), 8, 8),
        ("IIVWR", VWR_FIELDS.to_vec(), 8, 8),
        ("IIMTW", MTW_FIELDS.to_vec(), 2, 2),
        ("IIVHW", VHW_FIELDS.to_vec(), 8, 8),
        ("HEROT", ROT_FIELDS.to_vec(), 2, 2),
        ("ERRSA", RSA_FIELDS.to_vec(), 4, 4),
        ("ERRPM", RPM_FIELDS.to_vec(), 5, 5),
        // Four fields, or eight; five to seven are rejected by `vlw_field_count`.
        ("VWVLW", VLW_FIELDS.to_vec(), 4, 8),
        ("SDDBK", DBT_FIELDS.to_vec(), 6, 6),
        ("SDDBS", DBT_FIELDS.to_vec(), 6, 6),
        ("GPGSA", GSA_FIELDS.to_vec(), 17, 18),
        ("GPGST", GST_FIELDS.to_vec(), 8, 8),
        ("GPGBS", GBS_FIELDS.to_vec(), 8, 10),
        ("GNGRS", GRS_FIELDS.to_vec(), 14, 16),
        ("IIOSD", OSD_FIELDS.to_vec(), 9, 9),
        // Two fields, or eight; the others are rejected by `dtm_field_count`.
        ("GPDTM", DTM_FIELDS.to_vec(), 2, 8),
        // Six fields, or ten; seven to nine are rejected by `vbw_field_count`.
        ("VMVBW", VBW_FIELDS.to_vec(), 6, 10),
        ("RATTM", TTM_FIELDS.to_vec(), 13, 15),
        ("RATLL", TLL_FIELDS.to_vec(), 9, 9),
        // Pairs; an odd count is rejected by `tlb_reads_every_pair`.
        ("RATLB", TLB_FIELDS.to_vec(), 2, MAX_LIST_FIELDS),
        ("AGHSC", HSC_FIELDS.to_vec(), 4, 4),
        ("IIVPW", VPW_FIELDS.to_vec(), 4, 4),
        ("RARSD", RSD_FIELDS.to_vec(), 13, 13),
        ("GPMSK", MSK_FIELDS.to_vec(), 5, 5),
        ("GPMSS", MSS_FIELDS.to_vec(), 4, 5),
        ("GPALM", ALM_FIELDS.to_vec(), 15, 15),
        ("IISTN", STN_FIELDS.to_vec(), 1, 1),
        ("CDFSI", FSI_FIELDS.to_vec(), 4, 4),
        ("CDSFI", SFI_FIELDS.to_vec(), 4, MAX_LIST_FIELDS),
        ("GPAPA", APA_FIELDS.to_vec(), 10, 12),
        ("GPBEC", BEC_FIELDS.to_vec(), 12, 13),
        ("GPXTR", XTR_FIELDS.to_vec(), 3, 3),
        ("GPZFO", ZFO_FIELDS.to_vec(), 3, 3),
        ("LCGTD", GTD_FIELDS.to_vec(), 5, 5),
        ("LCRMA", RMA_FIELDS.to_vec(), 11, 12),
        ("GPTRF", TRF_FIELDS.to_vec(), 12, 12),
        ("IIHFB", HFB_FIELDS.to_vec(), 4, 4),
        ("IIITS", ITS_FIELDS.to_vec(), 2, 2),
        ("IITDS", TDS_FIELDS.to_vec(), 2, 2),
        ("IITFI", TFI_FIELDS.to_vec(), 3, 3),
        ("IITPC", TPC_FIELDS.to_vec(), 6, 6),
        ("IITPR", TPR_FIELDS.to_vec(), 6, 6),
        ("IITPT", TPT_FIELDS.to_vec(), 6, 6),
        ("LCGLC", GLC_FIELDS.to_vec(), 13, 13),
        ("LCLCD", LCD_FIELDS.to_vec(), 13, 13),
        ("OMOLN", OLN_FIELDS.to_vec(), 9, 9),
        ("DEDCN", DCN_FIELDS.to_vec(), 16, 16),
        ("TRGXA", GXA_FIELDS.to_vec(), 7, 7),
        ("VDALF", ALF_FIELDS.to_vec(), 13, MAX_LIST_FIELDS),
        // Four fields per entry; other counts are rejected by `alc_count_must_match_its_entries`.
        ("RAALC", ALC_FIELDS.to_vec(), 4, MAX_LIST_FIELDS),
        ("RAARC", ARC_FIELDS.to_vec(), 5, 5),
        ("RAACN", ACN_FIELDS.to_vec(), 6, 6),
        ("FRALA", ALA_FIELDS.to_vec(), 8, MAX_LIST_FIELDS),
        ("ECAPB", APB_FIELDS.to_vec(), 14, 15),
        ("ECBOD", BOD_FIELDS.to_vec(), 5, 6),
        ("GPBWC", BWC_FIELDS.to_vec(), 12, 13),
        ("GPBWR", BWC_FIELDS.to_vec(), 12, 13),
        ("GPRMB", RMB_FIELDS.to_vec(), 13, 14),
        ("ECWPL", WPL_FIELDS.to_vec(), 5, 5),
        ("GPXTE", XTE_FIELDS.to_vec(), 5, 6),
        ("GPWCV", WCV_FIELDS.to_vec(), 3, 4),
        ("GPZTG", ZTG_FIELDS.to_vec(), 3, 3),
        ("GPAAM", AAM_FIELDS.to_vec(), 5, 5),
        ("WIMDA", MDA_FIELDS.to_vec(), 20, 20),
        ("WIMTA", MTA_FIELDS.to_vec(), 2, 2),
        ("IIVWT", VWT_FIELDS.to_vec(), 8, 8),
        ("IIBWW", BWW_FIELDS.to_vec(), 6, 6),
        ("GPWNC", WNC_FIELDS.to_vec(), 6, 6),
        ("IIVDR", VDR_FIELDS.to_vec(), 6, 6),
        ("GPWDC", vec!["1.2", "N", "MARK2"], 3, 3),
        ("GPWDR", vec!["1.2", "N", "MARK2"], 3, 3),
        ("GPWFM", vec!["A"], 1, 1),
        // GSV: blocks of four after three, so some counts in between are rejected by
        // `gsv_field_counts`; RTE and R00 are lists that the framing bounds.
        ("GPGSV", GSV_FIELDS.to_vec(), 3, 52),
        ("GPRTE", RTE_FIELDS.to_vec(), 4, 123),
        ("GPR00", R00_FIELDS.to_vec(), 1, 123),
        // XDR: groups of four, so only multiples of four are accepted (`xdr_field_counts`). The
        // base is empty fields: 245 fields with text would not fit in 256 characters.
        ("HCXDR", vec![""; 4], 4, 244),
        ("GNTXT", TXT_FIELDS.to_vec(), 4, 123),
        ("GPALR", ALR_FIELDS.to_vec(), 5, 5),
        ("GPACK", ACK_FIELDS.to_vec(), 1, 1),
        ("CDDSC", DSC_FIELDS.to_vec(), 1, 11),
        ("CDDSE", DSE_FIELDS.to_vec(), 4, 20),
        ("AIVDM", VDM_FIELDS.to_vec(), 6, 6),
        ("AIVDO", VDM_FIELDS.to_vec(), 6, 6),
    ]
}

#[test]
fn field_count_and_extensions() {
    for (address, base, min, max) in field_count_cases() {
        // Too few fields.
        let few: Vec<&str> = base[..min - 1].to_vec();
        let b = if few.is_empty() {
            address.to_string()
        } else {
            format!("{address},{}", few.join(","))
        };
        assert_eq!(
            parse_body(&b),
            Err(ParseError::FieldCount { found: min - 1 }),
            "{address} with {} fields",
            min - 1
        );

        // Too many fields, written as empty fields so only the count can be wrong.
        let mut many: Vec<&str> = base.clone();
        many.resize(max + 1, "");
        let b = format!("{address},{}", many.join(","));
        assert_eq!(
            parse_body(&b),
            Err(ParseError::FieldCount { found: max + 1 }),
            "{address} with {} fields",
            max + 1
        );
    }

    // Only the address, and one empty field.
    assert_eq!(
        parse_body("GPRMC"),
        Err(ParseError::FieldCount { found: 0 })
    );
    assert_eq!(
        parse_body("GPRMC,"),
        Err(ParseError::FieldCount { found: 1 })
    );
}

#[test]
fn newer_version_extensions_are_ignored() {
    // RMC: mode indicator (NMEA 2.3) and navigation status (NMEA 4.1) after the 11 fields. They are
    // decoded since SPEC-0008, so apart from them the result is that of the 11-field sentence.
    let cleared = |body: &str| match parse_body(body) {
        Ok(Sentence::Rmc(mut r)) => {
            if let Validity::Valid(data) = &mut r.status {
                data.mode = None;
                data.navigation_status = None;
            }
            Sentence::Rmc(r)
        }
        other => panic!("expected an RMC from {body}, got {other:?}"),
    };
    let base = cleared(RMC);
    assert_eq!(cleared(&format!("{RMC},A")), base);
    assert_eq!(cleared(&format!("{RMC},D")), base);
    assert_eq!(cleared(&format!("{RMC},A,S")), base);

    // VTG: the mode indicator is optional; apart from it the sentence is the same.
    let without_mode = VTG.rsplit_once(',').expect("a comma").0;
    let mut expected = vtg(VTG);
    if let Validity::Valid(data) = &mut expected.status {
        data.mode = None;
    }
    assert_eq!(parse_body(without_mode), Ok(Sentence::Vtg(expected)));

    // DPT: the maximum-range field.
    assert_eq!(parse_body("SDDPT,10.5,0.5,"), parse_body(DPT));
    assert_eq!(parse_body("SDDPT,10.5,0.5,200"), parse_body(DPT));
}

// --- Criterion 13 -----------------------------------------------------------------------------

/// Calls `f` with every string of up to `max_len` bytes over `alphabet`, shortest first.
fn for_each_string(alphabet: &[u8], max_len: usize, f: &mut impl FnMut(&str)) {
    let mut indices: Vec<usize> = Vec::new();
    loop {
        let bytes: Vec<u8> = indices.iter().map(|&i| alphabet[i]).collect();
        f(std::str::from_utf8(&bytes).expect("ASCII alphabet"));
        // Next string in length-then-lexicographic order.
        let mut position = indices.len();
        loop {
            if position == 0 {
                indices.push(0);
                if indices.len() > max_len {
                    return;
                }
                break;
            }
            position -= 1;
            indices[position] += 1;
            if indices[position] < alphabet.len() {
                break;
            }
            indices[position] = 0;
        }
        if indices.len() > max_len {
            return;
        }
    }
}

/// The probes below take their sentences from `field_count_cases`, so a type added to `SUPPORTED`
/// fails here until it has a base example to probe.
#[test]
fn field_probes_cover_every_supported_sentence() {
    let mut probed: Vec<&str> = field_count_cases()
        .iter()
        .map(|case| &case.0[2..])
        .collect();
    let mut supported: Vec<&str> = SUPPORTED.iter().map(|s| s.sentence_type).collect();
    probed.sort_unstable();
    supported.sort_unstable();
    assert_eq!(probed, supported);
}

/// Every supported sentence's example decodes: the guard of the never-panics tests, so a decoder
/// that rejects everything cannot pass them.
fn assert_all_examples_decode() {
    for sample in [
        GLC, LCD, OLN, DCN, GXA, HFB, ITS, TDS, TFI, TPC, TPR, TPT, APA, BEC, XTR, ZFO, GTD, RMA,
        TRF, MSK, MSS, ALM, STN, FSI, SFI, RMC, GGA, VTG, HDT, DPT, DBT, GLL, GNS, ZDA, HDG, HDM,
        THS, MWV, MWD, VWR, MTW, VHW, ROT, RSA, RPM, VLW, VLW_FULL, DBK, DBS, GSA, GSA_SYSTEM, GST,
        GBS, GBS_SYSTEM, GRS, GRS_SYSTEM, OSD, APB, BOD, BWC, BWR, RMB, WPL, XTE, WCV, ZTG, AAM,
        MDA, MTA, VWT, BWW, WNC, VDR, WDC, DTM, DTM_SHORT, VBW, VBW_FULL, TTM, TLL, TLB, WDR, WFM,
        GSV, GSV_LAST, RTE, R00, XDR, TXT, ALR, ACK, DSC, DSC_ACK, DSE, PGRME, PGRMZ, PASHR, VDM,
        VDO, HSC, VPW, RSD, ALF, ALC, ARC, ACN, ALA,
    ] {
        assert!(
            parse_body(sample).is_ok(),
            "guard: {sample} decodes: {:?}",
            parse_body(sample)
        );
    }
}

/// The framing and address layer: short bodies, every one of them.
#[test]
fn never_panics_on_short_bodies() {
    assert_all_examples_decode();

    // Every ASCII body of up to two bytes, including control characters.
    let ascii: Vec<u8> = (0u8..128).collect();
    for_each_string(&ascii, 2, &mut |b| {
        let _ = parse_body(b);
    });

    // Every printable body of up to three bytes.
    let printable: Vec<u8> = (0x20u8..0x7F).collect();
    for_each_string(&printable, 3, &mut |b| {
        let _ = parse_body(b);
    });
}

/// The characters that decide what a field parser does: digits at both ends of the range, the
/// sign, the decimal point, the exponent, the letters that spell `inf` and `nan`, and the
/// hemisphere, status, unit and reference letters.
const FIELD_ALPHABET: &[u8] = b"09.-+eEinfaNSWAVKMTRLC";

/// The field parsers: every field of every supported sentence takes every value of up to three
/// bytes over `FIELD_ALPHABET`, with the other fields valid so the sentence gets that far. The
/// cost is about 7,000 parses per field and does not depend on the number of sentences or on
/// how many sentences share a parser.
#[test]
fn never_panics_on_any_short_field() {
    assert_all_examples_decode();
    let cases = field_count_cases();
    // On four threads, because it is by far the longest test.
    std::thread::scope(|scope| {
        for part in 0..4 {
            let cases = cases.iter().skip(part).step_by(4);
            scope.spawn(move || {
                for (address, base, _, _) in cases {
                    for index in 0..base.len() {
                        for_each_string(FIELD_ALPHABET, 3, &mut |value| {
                            let _ = parse_body(&body(address, base, &[(index, value)]));
                        });
                    }
                }
            });
        }
    });
}

/// The field splitter: how many fields there are and which of them are empty, for every
/// supported address and for a standard and a proprietary one that are not supported.
#[test]
fn never_panics_on_any_field_layout() {
    assert_all_examples_decode();
    let mut addresses: Vec<&str> = field_count_cases().iter().map(|case| case.0).collect();
    addresses.extend(["GPDTM", "PGRMM", "PGRME", "PGRMZ", "PASHR"]);
    for address in addresses {
        for_each_string(b",0A", 6, &mut |suffix| {
            let _ = parse_body(&format!("{address},{suffix}"));
        });
    }
}

/// Printable ASCII bytes, as a strategy for text of up to `max` characters.
fn printable_text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(0x20u8..0x7F, 0..=max)
        .prop_map(|bytes| String::from_utf8(bytes).expect("printable ASCII"))
}

/// A field alphabet that is mostly what real fields contain, so the numeric and letter paths run.
fn field_text() -> impl Strategy<Value = String> {
    const ALPHABET: &[u8] = b"0123456789.-+eEnNaAfFiIsSwWvVmMkKtTdD ";
    prop::collection::vec(prop::sample::select(ALPHABET), 0..=10)
        .prop_map(|bytes| String::from_utf8(bytes).expect("ASCII"))
}

proptest! {
    /// Any printable body of up to 76 characters (an 80-character sentence) with a correct
    /// checksum.
    #[test]
    fn never_panics_on_arbitrary_fields(
        address in prop::sample::select(vec![
            "GPRMC", "GPGGA", "GPVTG", "HEHDT", "SDDPT", "SDDBT", "GPGLL", "GNGNS", "GPZDA", "HCHDG",
            "HCHDM", "GPTHS", "WIMWV", "IIMWD", "IIVWR", "IIMTW", "IIVHW", "HEROT", "ERRSA", "ERRPM",
            "VWVLW", "SDDBK", "SDDBS", "GPGSA", "GPGST", "IIOSD", "ECAPB", "ECBOD", "GPBWC", "GPBWR", "GPRMB", "ECWPL", "GPXTE", "GPWCV",
            "GPZTG", "GPAAM", "GPGSV", "PGRMZ", "AIVDM", "AIVDO",
            "WIMDA", "WIMTA", "IIVWT", "IIBWW", "GPWNC", "IIVDR", "GPWDC", "GPWDR", "GPWFM", "GPRTE", "GPR00", "HCXDR", "GNTXT", "GPALR", "GPACK", "PGRME", "PASHR", "CDDSC", "CDDSE",
        ]),
        fields in prop::collection::vec(field_text(), 0..=14),
        free_text in printable_text(76),
    ) {
        assert_all_examples_decode();
        let structured = format!("{address},{}", fields.join(","));
        if structured.len() <= 76 {
            let _ = parse_body(&structured);
        }
        let _ = parse_body(&free_text);
    }

    /// Any text at all, with or without framing: an error or a value, never a panic.
    #[test]
    fn never_panics_on_any_text(text in any::<String>()) {
        assert_all_examples_decode();
        let _ = parse(&text);
    }
}

// --- Criterion 14 -----------------------------------------------------------------------------

fn date_of(field: &str) -> Result<Option<Date>, ParseError> {
    match parse_body(&body("GPRMC", &RMC_FIELDS, &[(8, field)]))? {
        Sentence::Rmc(r) => Ok(r.date),
        other => panic!("expected an RMC, got {other:?}"),
    }
}

#[test]
fn rmc_date_two_digit_year() {
    let cases = [
        ("230394", 1994, 3, 23),
        ("010180", 1980, 1, 1),
        ("311299", 1999, 12, 31),
        ("010100", 2000, 1, 1),
        ("010127", 2027, 1, 1),
        ("311279", 2079, 12, 31),
        // Leap days: 1980, 1996 and 2000 are leap years.
        ("290280", 1980, 2, 29),
        ("290296", 1996, 2, 29),
        ("290200", 2000, 2, 29),
    ];
    for (field, year, month, day) in cases {
        assert_eq!(
            date_of(field),
            Ok(Some(Date { year, month, day })),
            "{field}"
        );
    }
}

#[test]
fn rmc_impossible_date_rejected() {
    for field in [
        "300294",  // 30 February
        "290294",  // 29 February in a common year
        "290201",  // 29 February 2001
        "011394",  // month 13
        "010094",  // month 0
        "000194",  // day 0
        "320194",  // day 32
        "310494",  // 31 April
        "2303",    // too short
        "2303940", // too long
        "23039a",  // not digits
    ] {
        assert_eq!(date_of(field), Err(ParseError::InvalidDate), "{field}");
    }
}

#[test]
fn rmc_impossible_time_rejected() {
    // Beyond the spec's list: a time that cannot exist is rejected, not clamped (criterion 9's
    // rule applied to the time field). Flagged for review in the pull request.
    for field in ["240000", "126000", "123599.5", "12", "12a519"] {
        let b = body("GPRMC", &RMC_FIELDS, &[(0, field)]);
        assert_eq!(parse_body(&b), Err(ParseError::InvalidTime), "{field}");
    }
    let r = rmc(&body("GPRMC", &RMC_FIELDS, &[(0, "123519.25")]));
    assert_eq!(
        r.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.25
        })
    );
}

// --- Criterion 15 -----------------------------------------------------------------------------

/// What a corpus example demonstrates.
#[derive(Clone, Copy)]
enum Kind {
    /// A complete, valid sentence.
    Valid,
    /// A valid sentence in which the named field (an entry of `absent_cases`) is empty.
    Absent(&'static str),
    /// A sentence that must be rejected with exactly this error.
    Rejected(ParseError),
}

struct Example {
    sentence_type: &'static str,
    kind: Kind,
    body: &'static str,
}

use Kind::{Absent, Rejected, Valid};

const fn ex(sentence_type: &'static str, kind: Kind, body: &'static str) -> Example {
    Example {
        sentence_type,
        kind,
        body,
    }
}

/// Every supported sentence type needs entries here. Adding a type to `SUPPORTED` without
/// adding its examples fails `every_supported_sentence_has_examples`.
static CORPUS: &[Example] = &[
    ex("HFB", Valid, HFB),
    ex("HFB", Absent("footrope"), "IIHFB,,,12.0,M"),
    ex("HFB", Absent("bottom"), "IIHFB,4.5,M,,"),
    ex(
        "HFB",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "IIHFB,4.5,F,12.0,M",
    ),
    ex("ITS", Valid, ITS),
    ex("ITS", Absent("distance"), "IIITS,,"),
    ex(
        "ITS",
        Rejected(ParseError::OutOfRange(Field::Distance)),
        "IIITS,-1,M",
    ),
    ex("TDS", Valid, TDS),
    ex("TDS", Absent("distance"), "IITDS,,"),
    ex(
        "TDS",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "IITDS,80,F",
    ),
    ex("TFI", Valid, TFI),
    ex("TFI", Absent("first"), "IITFI,,0,2"),
    ex("TFI", Absent("second"), "IITFI,1,,2"),
    ex("TFI", Absent("third"), "IITFI,1,0,"),
    ex(
        "TFI",
        Rejected(ParseError::InvalidIndicator(Field::CatchSensor)),
        "IITFI,3,0,0",
    ),
    ex("TPC", Valid, TPC),
    ex("TPC", Absent("across"), "IITPC,,,250,M,60.5,M"),
    ex("TPC", Absent("along"), "IITPC,-10,M,,,60.5,M"),
    ex("TPC", Absent("depth"), "IITPC,-10,M,250,M,,"),
    ex(
        "TPC",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "IITPC,-10,M,250,M,-1,M",
    ),
    ex("TPR", Valid, TPR),
    ex("TPR", Absent("range"), "IITPR,,,185,P,60.5,M"),
    ex("TPR", Absent("bearing"), "IITPR,300,M,,P,60.5,M"),
    ex("TPR", Absent("depth"), "IITPR,300,M,185,P,,"),
    ex(
        "TPR",
        Rejected(ParseError::OutOfRange(Field::Bearing)),
        "IITPR,300,M,361,P,60.5,M",
    ),
    ex("TPT", Valid, TPT),
    ex("TPT", Absent("range"), "IITPT,,,185,P,60.5,M"),
    ex("TPT", Absent("bearing"), "IITPT,300,M,,P,60.5,M"),
    ex("TPT", Absent("depth"), "IITPT,300,M,185,P,,"),
    ex(
        "TPT",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "IITPT,300,F,185,P,60.5,M",
    ),
    ex(
        "GLC",
        Valid,
        "LCGLC,7980,11000.0,A,14123.4,A,26101.2,A,43222.1,B,61321.0,A,79876.5,A",
    ),
    ex(
        "GLC",
        Absent("repetition_interval"),
        "LCGLC,,11000.0,A,14123.4,A,26101.2,A,43222.1,B,61321.0,A,79876.5,A",
    ),
    ex(
        "GLC",
        Absent("master_arrival"),
        "LCGLC,7980,,A,14123.4,A,26101.2,A,43222.1,B,61321.0,A,79876.5,A",
    ),
    ex(
        "GLC",
        Absent("master_status"),
        "LCGLC,7980,11000.0,,14123.4,A,26101.2,A,43222.1,B,61321.0,A,79876.5,A",
    ),
    ex(
        "GLC",
        Absent("differences"),
        "LCGLC,7980,11000.0,A,,A,,A,,B,,A,,A",
    ),
    ex(
        "GLC",
        Rejected(ParseError::OutOfRange(Field::TimeDifference)),
        "LCGLC,7980,11000.0,A,-1,A,26101.2,A,43222.1,B,61321.0,A,79876.5,A",
    ),
    ex(
        "LCD",
        Valid,
        "LCLCD,7980,012,003,021,004,022,005,023,006,024,007,025,008",
    ),
    ex(
        "LCD",
        Absent("repetition_interval"),
        "LCLCD,,012,003,021,004,022,005,023,006,024,007,025,008",
    ),
    ex(
        "LCD",
        Absent("master_snr"),
        "LCLCD,7980,,003,021,004,022,005,023,006,024,007,025,008",
    ),
    ex(
        "LCD",
        Absent("master_ecd"),
        "LCLCD,7980,012,,021,004,022,005,023,006,024,007,025,008",
    ),
    ex("LCD", Absent("stations"), "LCLCD,7980,012,003,,,,,,,,,,"),
    ex(
        "LCD",
        Rejected(ParseError::InvalidNumber(Field::SignalValue)),
        "LCLCD,7980,012,003,x,004,022,005,023,006,024,007,025,008",
    ),
    ex("OLN", Valid, "OMOLN,AC,123,045,AD,456,046,BD,789,047"),
    ex("OLN", Absent("pairs"), "OMOLN,,,,,,,,,"),
    ex(
        "OLN",
        Rejected(ParseError::InvalidNumber(Field::SignalValue)),
        "OMOLN,AC,x,045,AD,456,046,BD,789,047",
    ),
    ex(
        "DCN",
        Valid,
        "DEDCN,05,I,16.5,A,C,32.1,A,E,54.9,V,A,A,V,0.2,N,1",
    ),
    ex(
        "DCN",
        Absent("chain"),
        "DEDCN,,I,16.5,A,C,32.1,A,E,54.9,V,A,A,V,0.2,N,1",
    ),
    ex(
        "DCN",
        Absent("lines"),
        "DEDCN,05,I,,A,C,,A,E,,V,A,A,V,0.2,N,1",
    ),
    ex(
        "DCN",
        Absent("uncertainty"),
        "DEDCN,05,I,16.5,A,C,32.1,A,E,54.9,V,A,A,V,,,1",
    ),
    ex(
        "DCN",
        Absent("basis"),
        "DEDCN,05,I,16.5,A,C,32.1,A,E,54.9,V,A,A,V,0.2,N,",
    ),
    ex(
        "DCN",
        Rejected(ParseError::InvalidIndicator(Field::Status)),
        "DEDCN,05,I,16.5,X,C,32.1,A,E,54.9,V,A,A,V,0.2,N,1",
    ),
    ex("GXA", Valid, "TRGXA,142536.00,4807.04,N,01131.00,E,DEST,11"),
    ex("GXA", Absent("time"), "TRGXA,,4807.04,N,01131.00,E,DEST,11"),
    ex("GXA", Absent("position"), "TRGXA,142536.00,,,,,DEST,11"),
    ex(
        "GXA",
        Absent("waypoint"),
        "TRGXA,142536.00,4807.04,N,01131.00,E,,11",
    ),
    ex(
        "GXA",
        Absent("satellite"),
        "TRGXA,142536.00,4807.04,N,01131.00,E,DEST,",
    ),
    ex(
        "GXA",
        Rejected(ParseError::InvalidTime),
        "TRGXA,25,4807.04,N,01131.00,E,DEST,11",
    ),
    ex("APA", Valid, APA),
    ex(
        "APA",
        Absent("cross_track"),
        "GPAPA,A,A,,R,N,V,V,011,M,DEST",
    ),
    ex(
        "APA",
        Absent("arrival_circle_entered"),
        "GPAPA,A,A,0.10,R,N,,V,011,M,DEST",
    ),
    ex(
        "APA",
        Absent("perpendicular_passed"),
        "GPAPA,A,A,0.10,R,N,V,,011,M,DEST",
    ),
    ex(
        "APA",
        Absent("bearing_origin_to_destination"),
        "GPAPA,A,A,0.10,R,N,V,V,,,DEST",
    ),
    ex(
        "APA",
        Absent("destination"),
        "GPAPA,A,A,0.10,R,N,V,V,011,M,",
    ),
    ex(
        "APA",
        Rejected(ParseError::InvalidUnit(Field::CrossTrack)),
        "GPAPA,A,A,0.10,R,X,V,V,011,M,DEST",
    ),
    ex("BEC", Valid, BEC),
    ex(
        "BEC",
        Absent("time"),
        "GPBEC,,5130.02,N,00046.34,W,213.8,T,218.0,M,4.6,N,EGLM",
    ),
    ex(
        "BEC",
        Absent("position"),
        "GPBEC,220516,,N,,W,213.8,T,218.0,M,4.6,N,EGLM",
    ),
    ex(
        "BEC",
        Absent("bearing_true"),
        "GPBEC,220516,5130.02,N,00046.34,W,,,218.0,M,4.6,N,EGLM",
    ),
    ex(
        "BEC",
        Absent("bearing_magnetic"),
        "GPBEC,220516,5130.02,N,00046.34,W,213.8,T,,,4.6,N,EGLM",
    ),
    ex(
        "BEC",
        Absent("distance"),
        "GPBEC,220516,5130.02,N,00046.34,W,213.8,T,218.0,M,,,EGLM",
    ),
    ex(
        "BEC",
        Absent("waypoint"),
        "GPBEC,220516,5130.02,N,00046.34,W,213.8,T,218.0,M,4.6,N,",
    ),
    ex(
        "BEC",
        Rejected(ParseError::InvalidTime),
        "GPBEC,2x0516,5130.02,N,00046.34,W,213.8,T,218.0,M,4.6,N,EGLM",
    ),
    ex("XTR", Valid, XTR),
    ex("XTR", Absent("cross_track"), "GPXTR,,L,N"),
    ex(
        "XTR",
        Rejected(ParseError::InvalidIndicator(Field::Steer)),
        "GPXTR,0.3,X,N",
    ),
    ex("ZFO", Valid, ZFO),
    ex("ZFO", Absent("time"), "GPZFO,,042359,ORIG"),
    ex("ZFO", Absent("elapsed"), "GPZFO,145832,,ORIG"),
    ex("ZFO", Absent("origin"), "GPZFO,145832,042359,"),
    ex(
        "ZFO",
        Rejected(ParseError::InvalidDuration),
        "GPZFO,145832,046000,ORIG",
    ),
    ex("GTD", Valid, GTD),
    ex("GTD", Absent("time_differences"), "LCGTD,,,,,"),
    ex(
        "GTD",
        Rejected(ParseError::OutOfRange(Field::TimeDifference)),
        "LCGTD,-1,,,,",
    ),
    ex("RMA", Valid, RMA),
    ex(
        "RMA",
        Absent("position"),
        "LCRMA,A,,N,,W,10.5,20.5,5.5,54.7,20.3,E",
    ),
    ex(
        "RMA",
        Absent("time_difference_a"),
        "LCRMA,A,4917.24,N,12309.57,W,,20.5,5.5,54.7,20.3,E",
    ),
    ex(
        "RMA",
        Absent("time_difference_b"),
        "LCRMA,A,4917.24,N,12309.57,W,10.5,,5.5,54.7,20.3,E",
    ),
    ex(
        "RMA",
        Absent("speed_over_ground"),
        "LCRMA,A,4917.24,N,12309.57,W,10.5,20.5,,54.7,20.3,E",
    ),
    ex(
        "RMA",
        Absent("course_over_ground"),
        "LCRMA,A,4917.24,N,12309.57,W,10.5,20.5,5.5,,20.3,E",
    ),
    ex(
        "RMA",
        Absent("magnetic_variation"),
        "LCRMA,A,4917.24,N,12309.57,W,10.5,20.5,5.5,54.7,,E",
    ),
    ex(
        "RMA",
        Rejected(ParseError::OutOfRange(Field::Course)),
        "LCRMA,A,4917.24,N,12309.57,W,10.5,20.5,5.5,361,20.3,E",
    ),
    ex("TRF", Valid, TRF),
    ex(
        "TRF",
        Absent("time"),
        "GPTRF,,230394,4807.04,N,01131.00,E,45,3,120,0.5,11,A",
    ),
    ex(
        "TRF",
        Absent("date"),
        "GPTRF,123519,,4807.04,N,01131.00,E,45,3,120,0.5,11,A",
    ),
    ex(
        "TRF",
        Absent("position"),
        "GPTRF,123519,230394,,N,,E,45,3,120,0.5,11,A",
    ),
    ex(
        "TRF",
        Absent("elevation"),
        "GPTRF,123519,230394,4807.04,N,01131.00,E,,3,120,0.5,11,A",
    ),
    ex(
        "TRF",
        Absent("iterations"),
        "GPTRF,123519,230394,4807.04,N,01131.00,E,45,,120,0.5,11,A",
    ),
    ex(
        "TRF",
        Absent("doppler_intervals"),
        "GPTRF,123519,230394,4807.04,N,01131.00,E,45,3,,0.5,11,A",
    ),
    ex(
        "TRF",
        Absent("update_distance"),
        "GPTRF,123519,230394,4807.04,N,01131.00,E,45,3,120,,11,A",
    ),
    ex(
        "TRF",
        Absent("satellite"),
        "GPTRF,123519,230394,4807.04,N,01131.00,E,45,3,120,0.5,,A",
    ),
    ex(
        "TRF",
        Rejected(ParseError::OutOfRange(Field::Elevation)),
        "GPTRF,123519,230394,4807.04,N,01131.00,E,91,3,120,0.5,11,A",
    ),
    ex("MSK", Valid, MSK),
    ex("MSK", Absent("frequency"), "GPMSK,,M,100,M,10"),
    ex("MSK", Absent("frequency_mode"), "GPMSK,293.0,,100,M,10"),
    ex("MSK", Absent("bit_rate"), "GPMSK,293.0,M,,M,10"),
    ex("MSK", Absent("bit_rate_mode"), "GPMSK,293.0,M,100,,10"),
    ex("MSK", Absent("status_interval"), "GPMSK,293.0,M,100,M,"),
    ex(
        "MSK",
        Rejected(ParseError::InvalidIndicator(Field::Mode)),
        "GPMSK,293.0,X,100,M,10",
    ),
    ex("MSS", Valid, MSS),
    ex("MSS", Absent("signal_strength"), "GPMSS,,27,318.0,100,2"),
    ex("MSS", Absent("snr"), "GPMSS,55,,318.0,100,2"),
    ex("MSS", Absent("frequency"), "GPMSS,55,27,,100,2"),
    ex("MSS", Absent("bit_rate"), "GPMSS,55,27,318.0,,2"),
    ex("MSS", Absent("channel"), "GPMSS,55,27,318.0,100,"),
    ex(
        "MSS",
        Rejected(ParseError::OutOfRange(Field::Frequency)),
        "GPMSS,55,27,-1,100,2",
    ),
    ex("ALM", Valid, ALM),
    ex(
        "ALM",
        Absent("total"),
        "GPALM,,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("number"),
        "GPALM,1,,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("satellite"),
        "GPALM,1,1,,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("week"),
        "GPALM,1,1,15,,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("health"),
        "GPALM,1,1,15,1159,,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("eccentricity"),
        "GPALM,1,1,15,1159,00,,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("reference_time"),
        "GPALM,1,1,15,1159,00,441D,,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("inclination"),
        "GPALM,1,1,15,1159,00,441D,4E,,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("ascension_rate"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("sqrt_semi_major_axis"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("argument_of_perigee"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,,686E81,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("ascension_node"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,,58CBE1,0A4,001",
    ),
    ex(
        "ALM",
        Absent("mean_anomaly"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,,0A4,001",
    ),
    ex(
        "ALM",
        Absent("clock_f0"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,,001",
    ),
    ex(
        "ALM",
        Absent("clock_f1"),
        "GPALM,1,1,15,1159,00,441D,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,",
    ),
    ex(
        "ALM",
        Rejected(ParseError::InvalidNumber(Field::Almanac)),
        "GPALM,1,1,15,1159,00,44G1,4E,16BE,FD5E,A10C9F,4A2DA4,686E81,58CBE1,0A4,001",
    ),
    ex("STN", Valid, STN),
    ex("STN", Absent("number"), "IISTN,"),
    ex(
        "STN",
        Rejected(ParseError::OutOfRange(Field::Number)),
        "IISTN,100",
    ),
    ex("FSI", Valid, FSI),
    ex("FSI", Absent("transmit"), "CDFSI,,026140,m,5"),
    ex("FSI", Absent("receive"), "CDFSI,020230,,m,5"),
    ex("FSI", Absent("mode"), "CDFSI,020230,026140,,5"),
    ex("FSI", Absent("power"), "CDFSI,020230,026140,m,"),
    ex(
        "FSI",
        Rejected(ParseError::OutOfRange(Field::Power)),
        "CDFSI,020230,026140,m,10",
    ),
    ex("SFI", Valid, SFI),
    ex("SFI", Absent("total"), "CDSFI,,1,156800,m"),
    ex("SFI", Absent("number"), "CDSFI,1,,156800,m"),
    ex("SFI", Absent("frequency"), "CDSFI,1,1,,m"),
    ex("SFI", Absent("mode"), "CDSFI,1,1,156800,"),
    ex(
        "SFI",
        Rejected(ParseError::OutOfRange(Field::Number)),
        "CDSFI,1,2,156800,m",
    ),
    ex("HSC", Valid, HSC),
    ex("HSC", Absent("heading_true"), "AGHSC,,,39.0,M"),
    ex("HSC", Absent("heading_magnetic"), "AGHSC,40.1,T,,"),
    ex(
        "HSC",
        Rejected(ParseError::InvalidUnit(Field::Heading)),
        "AGHSC,40.1,M,39.0,M",
    ),
    ex("VPW", Valid, VPW),
    ex("VPW", Absent("speed"), "IIVPW,,,,"),
    ex(
        "VPW",
        Rejected(ParseError::InconsistentSpeed),
        "IIVPW,4.5,N,6.7,M",
    ),
    ex("RSD", Valid, RSD),
    ex(
        "RSD",
        Absent("origin1_range"),
        "RARSD,,10,2.5,20,0.5,30,4.5,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("origin1_bearing"),
        "RARSD,1.5,,2.5,20,0.5,30,4.5,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("marker1"),
        "RARSD,1.5,10,,20,0.5,30,4.5,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("line1"),
        "RARSD,1.5,10,2.5,,0.5,30,4.5,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("origin2_range"),
        "RARSD,1.5,10,2.5,20,,30,4.5,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("origin2_bearing"),
        "RARSD,1.5,10,2.5,20,0.5,,4.5,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("marker2"),
        "RARSD,1.5,10,2.5,20,0.5,30,,40,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("line2"),
        "RARSD,1.5,10,2.5,20,0.5,30,4.5,,3.5,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("cursor_range"),
        "RARSD,1.5,10,2.5,20,0.5,30,4.5,40,,50,6,N,H",
    ),
    ex(
        "RSD",
        Absent("cursor_bearing"),
        "RARSD,1.5,10,2.5,20,0.5,30,4.5,40,3.5,,6,N,H",
    ),
    ex(
        "RSD",
        Absent("range_scale"),
        "RARSD,1.5,10,2.5,20,0.5,30,4.5,40,3.5,50,,N,H",
    ),
    ex(
        "RSD",
        Absent("orientation"),
        "RARSD,1.5,10,2.5,20,0.5,30,4.5,40,3.5,50,6,N,",
    ),
    ex(
        "RSD",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "RARSD,1.5,10,2.5,20,0.5,30,4.5,40,3.5,50,6,X,H",
    ),
    ex("ALF", Valid, ALF),
    ex("ALC", Valid, ALC),
    ex("ARC", Valid, ARC),
    ex("ACN", Valid, ACN),
    ex("ALA", Valid, ALA),
    ex(
        "ALF",
        Absent("total"),
        "VDALF,,1,0,081000,B,A,V,SAL,001,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("number"),
        "VDALF,1,,0,081000,B,A,V,SAL,001,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("message_id"),
        "VDALF,1,1,,081000,B,A,V,SAL,001,2,3,0,t",
    ),
    ex("ALF", Absent("time"), "VDALF,1,1,0,,B,A,V,SAL,001,2,3,0,t"),
    ex(
        "ALF",
        Absent("category"),
        "VDALF,1,1,0,081000,,A,V,SAL,001,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("priority"),
        "VDALF,1,1,0,081000,B,,V,SAL,001,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("state"),
        "VDALF,1,1,0,081000,B,A,,SAL,001,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("manufacturer"),
        "VDALF,1,1,0,081000,B,A,V,,001,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("identifier"),
        "VDALF,1,1,0,081000,B,A,V,SAL,,2,3,0,t",
    ),
    ex(
        "ALF",
        Absent("instance"),
        "VDALF,1,1,0,081000,B,A,V,SAL,001,,3,0,t",
    ),
    ex(
        "ALF",
        Absent("revision"),
        "VDALF,1,1,0,081000,B,A,V,SAL,001,2,,0,t",
    ),
    ex(
        "ALF",
        Absent("escalation"),
        "VDALF,1,1,0,081000,B,A,V,SAL,001,2,3,,t",
    ),
    ex(
        "ALF",
        Absent("text"),
        "VDALF,1,1,0,081000,B,A,V,SAL,001,2,3,0,",
    ),
    ex(
        "ALF",
        Rejected(ParseError::OutOfRange(Field::Total)),
        "VDALF,3,1,0,,B,A,V,SAL,1,2,3,0,t",
    ),
    ex("ALC", Absent("total"), "RAALC,,01,05,01,SAL,1,2,3"),
    ex("ALC", Absent("number"), "RAALC,01,,05,01,SAL,1,2,3"),
    ex("ALC", Absent("message_id"), "RAALC,01,01,,01,SAL,1,2,3"),
    ex("ALC", Absent("manufacturer"), "RAALC,01,01,05,01,,1,2,3"),
    ex("ALC", Absent("identifier"), "RAALC,01,01,05,01,SAL,,2,3"),
    ex("ALC", Absent("instance"), "RAALC,01,01,05,01,SAL,1,,3"),
    ex("ALC", Absent("revision"), "RAALC,01,01,05,01,SAL,1,2,"),
    ex(
        "ALC",
        Rejected(ParseError::OutOfRange(Field::AlertIdentifier)),
        "RAALC,01,01,05,01,SAL,100000,2,3",
    ),
    ex("ARC", Absent("time"), "RAARC,,TCK,002,1,A"),
    ex("ARC", Absent("manufacturer"), "RAARC,220516,,002,1,A"),
    ex("ARC", Absent("identifier"), "RAARC,220516,TCK,,1,A"),
    ex("ARC", Absent("instance"), "RAARC,220516,TCK,002,,A"),
    ex("ARC", Absent("command"), "RAARC,220516,TCK,002,1,"),
    ex(
        "ARC",
        Rejected(ParseError::InvalidTime),
        "RAARC,2x0516,TCK,002,1,A",
    ),
    ex("ACN", Absent("time"), "RAACN,,TCK,002,1,A,C"),
    ex("ACN", Absent("manufacturer"), "RAACN,220516,,002,1,A,C"),
    ex("ACN", Absent("identifier"), "RAACN,220516,TCK,,1,A,C"),
    ex("ACN", Absent("instance"), "RAACN,220516,TCK,002,,A,C"),
    ex("ACN", Absent("command"), "RAACN,220516,TCK,002,1,,C"),
    ex("ACN", Absent("status_flag"), "RAACN,220516,TCK,002,1,A,"),
    ex(
        "ACN",
        Rejected(ParseError::InvalidTime),
        "RAACN,2x0516,TCK,002,1,A,C",
    ),
    ex("ALA", Absent("time"), "FRALA,,FR,OT,00,901,N,V,t"),
    ex("ALA", Absent("system"), "FRALA,143955,,OT,00,901,N,V,t"),
    ex("ALA", Absent("subsystem"), "FRALA,143955,FR,,00,901,N,V,t"),
    ex("ALA", Absent("instance"), "FRALA,143955,FR,OT,,901,N,V,t"),
    ex("ALA", Absent("type"), "FRALA,143955,FR,OT,00,,N,V,t"),
    ex("ALA", Absent("condition"), "FRALA,143955,FR,OT,00,901,,V,t"),
    ex(
        "ALA",
        Absent("acknowledge_state"),
        "FRALA,143955,FR,OT,00,901,N,,t",
    ),
    ex("ALA", Absent("message"), "FRALA,143955,FR,OT,00,901,N,V,"),
    ex(
        "ALA",
        Rejected(ParseError::InvalidTime),
        "FRALA,2x0516,FR,OT,00,901,N,V,t",
    ),
    ex("DTM", Valid, DTM),
    ex("VBW", Valid, VBW_FULL),
    ex("TTM", Valid, TTM),
    ex("TLL", Valid, TLL),
    ex("TLB", Valid, TLB),
    ex("DTM", Valid, DTM_SHORT),
    ex(
        "DTM",
        Absent("local_datum"),
        "GPDTM,,CH95,0.08,N,0.07,E,-47.7,W84",
    ),
    ex(
        "DTM",
        Absent("subdivision"),
        "GPDTM,999,,0.08,N,0.07,E,-47.7,W84",
    ),
    ex(
        "DTM",
        Absent("latitude_offset"),
        "GPDTM,999,CH95,,N,0.07,E,-47.7,W84",
    ),
    ex(
        "DTM",
        Absent("longitude_offset"),
        "GPDTM,999,CH95,0.08,N,,E,-47.7,W84",
    ),
    ex(
        "DTM",
        Absent("altitude_offset"),
        "GPDTM,999,CH95,0.08,N,0.07,E,,W84",
    ),
    ex(
        "DTM",
        Absent("reference_datum"),
        "GPDTM,999,CH95,0.08,N,0.07,E,-47.7,",
    ),
    ex(
        "VBW",
        Absent("water_longitudinal"),
        "VMVBW,,-0.2,A,5.4,0.3,A,-0.1,A,0.2,A",
    ),
    ex(
        "VBW",
        Absent("water_transverse"),
        "VMVBW,5.1,,A,5.4,0.3,A,-0.1,A,0.2,A",
    ),
    ex(
        "VBW",
        Absent("ground_longitudinal"),
        "VMVBW,5.1,-0.2,A,,0.3,A,-0.1,A,0.2,A",
    ),
    ex(
        "VBW",
        Absent("ground_transverse"),
        "VMVBW,5.1,-0.2,A,5.4,,A,-0.1,A,0.2,A",
    ),
    ex(
        "VBW",
        Absent("stern_water_transverse"),
        "VMVBW,5.1,-0.2,A,5.4,0.3,A,,A,0.2,A",
    ),
    ex(
        "VBW",
        Absent("stern_ground_transverse"),
        "VMVBW,5.1,-0.2,A,5.4,0.3,A,-0.1,A,,A",
    ),
    ex(
        "TTM",
        Absent("number"),
        "RATTM,,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("distance"),
        "RATTM,02,,170.5,T,0.16,264.4,T,1.42,36.9,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("bearing"),
        "RATTM,02,1.43,,T,0.16,264.4,T,1.42,36.9,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("speed"),
        "RATTM,02,1.43,170.5,T,,264.4,T,1.42,36.9,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("course"),
        "RATTM,02,1.43,170.5,T,0.16,,T,1.42,36.9,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("cpa"),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,,36.9,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("time_to_cpa"),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,,N,test,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("name"),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,,T,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("status"),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,test,,R,020915,M",
    ),
    ex(
        "TTM",
        Absent("time"),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,test,T,R,,M",
    ),
    ex(
        "TTM",
        Absent("acquisition"),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,test,T,R,020915,",
    ),
    ex(
        "TLL",
        Absent("number"),
        "RATLL,,3646.54266,N,00235.37778,W,test,020915,L,R",
    ),
    ex(
        "TLL",
        Absent("position"),
        "RATLL,1,,N,00235.37778,W,test,020915,L,R",
    ),
    ex(
        "TLL",
        Absent("name"),
        "RATLL,1,3646.54266,N,00235.37778,W,,020915,L,R",
    ),
    ex(
        "TLL",
        Absent("time"),
        "RATLL,1,3646.54266,N,00235.37778,W,test,,L,R",
    ),
    ex(
        "TLL",
        Absent("status"),
        "RATLL,1,3646.54266,N,00235.37778,W,test,020915,,R",
    ),
    ex("TLB", Absent("number"), "RATLB,,XXX"),
    ex("TLB", Absent("label"), "RATLB,1,"),
    ex(
        "DTM",
        Rejected(ParseError::OutOfRange(Field::Latitude)),
        "GPDTM,999,,-1,N,0.0,E,0,W84",
    ),
    ex(
        "VBW",
        Rejected(ParseError::InvalidIndicator(Field::Status)),
        "VMVBW,5.1,0.1,X,5.4,0.3,A",
    ),
    ex(
        "TTM",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,X,,T,,,M",
    ),
    ex(
        "TLL",
        Rejected(ParseError::OutOfRange(Field::TargetNumber)),
        "RATLL,1024,3646.5,N,00235.3,W,,,,",
    ),
    ex(
        "TLB",
        Rejected(ParseError::OutOfRange(Field::TargetNumber)),
        "RATLB,1024,XXX",
    ),
    ex("APB", Absent("mode"), APB),
    ex(
        "MDA",
        Absent("absolute_humidity"),
        "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex("WDC", Valid, WDC),
    ex("WDC", Absent("distance"), "GPWDC,,N,MARK2"),
    ex("WDC", Absent("waypoint"), "GPWDC,1.2,N,"),
    ex("WDR", Valid, WDR),
    ex("WDR", Absent("distance"), "GPWDR,,N,MARK2"),
    ex("WDR", Absent("waypoint"), "GPWDR,1.2,N,"),
    ex(
        "WDC",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "GPWDC,1.2,K,MARK2",
    ),
    ex(
        "WDR",
        Rejected(ParseError::OutOfRange(Field::Distance)),
        "GPWDR,-1,N,MARK2",
    ),
    ex(
        "WFM",
        Rejected(ParseError::InvalidIndicator(Field::RouteFollowing)),
        "GPWFM,X",
    ),
    ex("WFM", Valid, WFM),
    ex("WFM", Absent("following_route"), "GPWFM,"),
    ex("BWW", Valid, BWW),
    ex(
        "BWW",
        Absent("bearing_true"),
        "IIBWW,,T,092.5,M,MARK2,MARK1",
    ),
    ex(
        "BWW",
        Absent("bearing_magnetic"),
        "IIBWW,085.0,T,,M,MARK2,MARK1",
    ),
    ex("BWW", Absent("destination"), "IIBWW,085.0,T,092.5,M,,MARK1"),
    ex("BWW", Absent("origin"), "IIBWW,085.0,T,092.5,M,MARK2,"),
    ex(
        "BWW",
        Rejected(ParseError::InvalidUnit(Field::Bearing)),
        "IIBWW,085.0,M,092.5,M,MARK2,MARK1",
    ),
    ex("WNC", Valid, WNC),
    ex("WNC", Absent("distance"), "GPWNC,,N,,K,MARK2,MARK1"),
    ex("WNC", Absent("destination"), "GPWNC,6.8,N,12.6,K,,MARK1"),
    ex("WNC", Absent("origin"), "GPWNC,6.8,N,12.6,K,MARK2,"),
    ex(
        "WNC",
        Rejected(ParseError::InconsistentDistance),
        "GPWNC,6.8,N,20.0,K,MARK2,MARK1",
    ),
    ex("VDR", Valid, VDR),
    ex("VDR", Absent("set_true"), "IIVDR,,T,265.0,M,1.2,N"),
    ex("VDR", Absent("set_magnetic"), "IIVDR,270.0,T,,M,1.2,N"),
    ex("VDR", Absent("drift"), "IIVDR,270.0,T,265.0,M,,N"),
    ex(
        "VDR",
        Rejected(ParseError::InvalidUnit(Field::Drift)),
        "IIVDR,270.0,T,265.0,M,1.2,K",
    ),
    ex("GSV", Valid, GSV),
    ex("GSV", Valid, GSV_LAST),
    ex(
        "GSV",
        Absent("satellites_in_view"),
        "GPGSV,3,1,,03,03,111,00",
    ),
    ex("GSV", Absent("satellite_id"), "GPGSV,3,1,11,,03,111,00"),
    ex("GSV", Absent("elevation"), "GPGSV,3,1,11,03,,111,00"),
    ex("GSV", Absent("azimuth"), "GPGSV,3,1,11,03,03,,00"),
    ex("GSV", Absent("snr"), "GPGSV,3,1,11,03,03,111,"),
    ex("GSV", Absent("signal_id"), "GPGSV,3,1,11,03,03,111,00,"),
    ex(
        "GSV",
        Rejected(ParseError::OutOfRange(Field::Total)),
        "GPGSV,0,1,11,03,03,111,00",
    ),
    ex("RTE", Valid, RTE),
    ex("RTE", Absent("mode"), "GPRTE,2,1,,ROUTE1,A,B,C"),
    ex("RTE", Absent("route_id"), "GPRTE,2,1,c,,A,B,C"),
    ex(
        "RTE",
        Rejected(ParseError::InvalidIndicator(Field::Mode)),
        "GPRTE,2,1,x,ROUTE1,A,B,C",
    ),
    ex("R00", Valid, R00),
    ex("R00", Rejected(ParseError::EmptyRouteEntry), "GPR00,A,,C"),
    ex("XDR", Valid, XDR),
    ex("XDR", Absent("type"), "HCXDR,,171,D,PITCH"),
    ex("XDR", Absent("value"), "HCXDR,A,,D,PITCH"),
    ex("XDR", Absent("unit"), "HCXDR,A,171,,PITCH"),
    ex("XDR", Absent("name"), "HCXDR,A,171,D,"),
    ex(
        "XDR",
        Rejected(ParseError::InvalidNumber(Field::Value)),
        "HCXDR,A,x,D,PITCH",
    ),
    ex("TXT", Valid, TXT),
    ex("TXT", Absent("text_id"), "GNTXT,01,01,,hello"),
    ex("TXT", Absent("text"), "GNTXT,01,01,02,"),
    ex(
        "TXT",
        Rejected(ParseError::OutOfRange(Field::Total)),
        "GNTXT,00,01,02,hello",
    ),
    ex("ALR", Valid, ALR),
    ex("ALR", Absent("time"), "GPALR,,015,A,V,Depth alarm"),
    ex("ALR", Absent("alarm"), "GPALR,123045.00,,A,V,Depth alarm"),
    ex(
        "ALR",
        Absent("condition"),
        "GPALR,123045.00,015,,V,Depth alarm",
    ),
    ex(
        "ALR",
        Absent("acknowledge"),
        "GPALR,123045.00,015,A,,Depth alarm",
    ),
    ex("ALR", Absent("text"), "GPALR,123045.00,015,A,V,"),
    ex(
        "ALR",
        Rejected(ParseError::InvalidIndicator(Field::Condition)),
        "GPALR,123045.00,015,X,V,Depth alarm",
    ),
    ex("DSC", Valid, DSC),
    ex("DSC", Valid, DSC_ACK),
    ex(
        "DSC",
        Absent("format"),
        "CDDSC,,3380400790,12,06,00,1423108312,2019,,,S,E",
    ),
    ex(
        "DSC",
        Absent("address"),
        "CDDSC,12,,12,06,00,1423108312,2019,,,S,E",
    ),
    ex(
        "DSC",
        Absent("category"),
        "CDDSC,12,3081234000,,07,00,0354013946,0657,,,S,E",
    ),
    ex(
        "DSC",
        Absent("first"),
        "CDDSC,12,3380400790,12,,00,1423108312,2019,,,S,E",
    ),
    ex(
        "DSC",
        Absent("second"),
        "CDDSC,12,3380400790,12,06,,1423108312,2019,,,S,E",
    ),
    ex(
        "DSC",
        Absent("position"),
        "CDDSC,12,3380400790,12,06,00,,2019,,,S,E",
    ),
    ex(
        "DSC",
        Absent("time"),
        "CDDSC,12,3380400790,12,06,00,1423108312,,,,S,E",
    ),
    ex("DSC", Absent("distress_mmsi"), DSC),
    ex("DSC", Absent("nature"), DSC_ACK),
    ex(
        "DSC",
        Absent("end"),
        "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,,E",
    ),
    ex(
        "DSC",
        Rejected(ParseError::InvalidNumber(Field::DscCode)),
        "CDDSC,12,3380400790,12,6,00,1423108312,2019,,,S,E",
    ),
    ex("DSE", Valid, DSE),
    ex("DSE", Absent("flag"), "CDDSE,1,1,,3380400790,00,45894494"),
    ex("DSE", Absent("address"), "CDDSE,1,1,A,,00,45894494"),
    ex(
        "DSE",
        Rejected(ParseError::OutOfRange(Field::Number)),
        "CDDSE,1,2,A,3380400790,00,45894494",
    ),
    ex("ACK", Valid, ACK),
    ex("ACK", Absent("alarm"), "GPACK,"),
    ex("VDM", Valid, VDM),
    ex(
        "VDM",
        Absent("sequence"),
        "AIVDM,1,1,,A,15MwkT1P37G?fl0EJbR0OwT0@MS,0",
    ),
    ex(
        "VDM",
        Absent("channel"),
        "AIVDM,1,1,,,15MwkT1P37G?fl0EJbR0OwT0@MS,0",
    ),
    ex(
        "VDM",
        Rejected(ParseError::InvalidIndicator(Field::Channel)),
        "AIVDM,1,1,,C,15MwkT1P37G?fl0EJbR0OwT0@MS,0",
    ),
    ex("VDO", Valid, VDO),
    ex("VDO", Absent("sequence"), VDO),
    ex(
        "VDO",
        Absent("channel"),
        "AIVDO,1,1,,,15MwkT1P37G?fl0EJbR0OwT0@MS,0",
    ),
    ex(
        "VDO",
        Rejected(ParseError::OutOfRange(Field::FillBits)),
        "AIVDO,1,1,,B,15MwkT1P37G?fl0EJbR0OwT0@MS,6",
    ),
    ex(
        "ACK",
        Rejected(ParseError::OutOfRange(Field::Alarm)),
        "GPACK,1000",
    ),
    ex("RMC", Valid, RMC),
    ex(
        "RMC",
        Absent("time"),
        "GPRMC,,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("date"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,,003.1,W",
    ),
    ex(
        "RMC",
        Absent("position"),
        "GPRMC,123519,A,,,,,022.4,084.4,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("speed"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,,084.4,230394,003.1,W",
    ),
    ex(
        "RMC",
        Absent("course"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,,230394,003.1,W",
    ),
    ex("RMC", Absent("mode"), RMC),
    ex(
        "RMC",
        Absent("navigation_status"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A",
    ),
    ex(
        "RMC",
        Rejected(ParseError::InvalidIndicator(Field::NavigationStatus)),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A,X",
    ),
    ex(
        "VTG",
        Absent("mode"),
        "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K",
    ),
    ex(
        "RMC",
        Absent("variation"),
        "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,,",
    ),
    ex(
        "RMC",
        Rejected(ParseError::OutOfRange(Field::Speed)),
        "GPRMC,123519,A,4807.038,N,01131.000,E,-1.0,084.4,230394,003.1,W",
    ),
    ex("GGA", Valid, GGA),
    ex(
        "GGA",
        Absent("time"),
        "GPGGA,,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("position"),
        "GPGGA,123519,,,,,1,08,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("quality"),
        "GPGGA,123519,4807.038,N,01131.000,E,,08,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("satellites"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,,0.9,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("hdop"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,,545.4,M,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("altitude"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,,,46.9,M,,",
    ),
    ex(
        "GGA",
        Absent("geoid_separation"),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,,,,",
    ),
    ex(
        "GGA",
        Rejected(ParseError::InvalidUnit(Field::Altitude)),
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,F,46.9,M,,",
    ),
    ex("VTG", Valid, VTG),
    ex(
        "VTG",
        Absent("course_true"),
        "GPVTG,,T,034.4,M,005.5,N,010.2,K,A",
    ),
    ex(
        "VTG",
        Absent("course_magnetic"),
        "GPVTG,054.7,T,,M,005.5,N,010.2,K,A",
    ),
    ex("VTG", Absent("speed"), "GPVTG,054.7,T,034.4,M,,N,,K,A"),
    ex(
        "VTG",
        Rejected(ParseError::InconsistentSpeed),
        "GPVTG,054.7,T,034.4,M,005.0,N,009.5,K,A",
    ),
    ex("HDT", Valid, HDT),
    ex("HDT", Absent("heading"), "HEHDT,,T"),
    ex(
        "HDT",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "HEHDT,361.0,T",
    ),
    ex("DPT", Valid, DPT),
    ex("DPT", Absent("depth"), "SDDPT,,0.5"),
    ex("DPT", Absent("offset"), "SDDPT,10.5,"),
    ex(
        "DPT",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "SDDPT,-1.0,0.5",
    ),
    ex("DBT", Valid, DBT),
    ex("DBT", Absent("depth"), "SDDBT,,f,,M,,F"),
    ex(
        "DBT",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "SDDBT,,f,-1.0,M,,F",
    ),
    // SPEC-0007 group 1.
    ex("GLL", Valid, GLL),
    ex("GLL", Absent("time"), "GPGLL,4807.038,N,01131.000,E,,A,A"),
    ex("GLL", Absent("position"), "GPGLL,,,,,123519,A,A"),
    ex(
        "GLL",
        Absent("mode"),
        "GPGLL,4807.038,N,01131.000,E,123519,A,",
    ),
    ex(
        "GLL",
        Rejected(ParseError::InvalidHemisphere(Field::Latitude)),
        "GPGLL,4807.038,,01131.000,E,123519,A,A",
    ),
    ex("GNS", Valid, GNS),
    ex(
        "GNS",
        Absent("time"),
        "GNGNS,,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,,",
    ),
    ex(
        "GNS",
        Absent("position"),
        "GNGNS,123519.00,,,,,AD,12,0.9,545.4,46.9,,",
    ),
    ex(
        "GNS",
        Absent("satellites"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,,0.9,545.4,46.9,,",
    ),
    ex(
        "GNS",
        Absent("hdop"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,,545.4,46.9,,",
    ),
    ex(
        "GNS",
        Absent("altitude"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,,46.9,,",
    ),
    ex(
        "GNS",
        Absent("geoid_separation"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,,,",
    ),
    ex(
        "GNS",
        Absent("differential_age"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,,0123",
    ),
    ex(
        "GNS",
        Absent("differential_station"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,2.0,",
    ),
    ex(
        "GNS",
        Absent("navigation_status"),
        "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,,,",
    ),
    ex(
        "GNS",
        Rejected(ParseError::InvalidIndicator(Field::Mode)),
        "GNGNS,123519.00,4807.038,N,01131.000,E,a,12,0.9,545.4,46.9,,",
    ),
    ex("ZDA", Valid, ZDA),
    ex("ZDA", Absent("time"), "GPZDA,,23,03,1994,00,00"),
    ex("ZDA", Absent("date"), "GPZDA,123519.00,,,,00,00"),
    ex("ZDA", Absent("local_zone"), "GPZDA,123519.00,23,03,1994,,"),
    ex(
        "ZDA",
        Rejected(ParseError::InvalidDate),
        "GPZDA,123519.00,30,02,1994,00,00",
    ),
    ex("HDG", Valid, HDG),
    ex("HDG", Absent("heading"), "HCHDG,,1.2,E,12.6,W"),
    ex("HDG", Absent("deviation"), "HCHDG,98.3,,,12.6,W"),
    ex("HDG", Absent("variation"), "HCHDG,98.3,1.2,E,,"),
    ex(
        "HDG",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "HCHDG,361.0,1.2,E,12.6,W",
    ),
    ex("HDM", Valid, HDM),
    ex("HDM", Absent("heading"), "HCHDM,,M"),
    ex(
        "HDM",
        Rejected(ParseError::InvalidUnit(Field::Heading)),
        "HCHDM,98.3,T",
    ),
    ex("MWV", Valid, MWV),
    ex("MWV", Absent("angle"), "WIMWV,,R,12.5,N,A"),
    ex("MWV", Absent("reference"), "WIMWV,045.0,,12.5,N,A"),
    ex("MWV", Absent("speed"), "WIMWV,045.0,R,,N,A"),
    ex(
        "MWV",
        Rejected(ParseError::InvalidUnit(Field::WindSpeed)),
        "WIMWV,045.0,R,12.5,X,A",
    ),
    ex("MWD", Valid, MWD),
    ex(
        "MWD",
        Absent("direction_true"),
        "IIMWD,,T,262.5,M,12.5,N,6.4,M",
    ),
    ex(
        "MWD",
        Absent("direction_magnetic"),
        "IIMWD,270.0,T,,M,12.5,N,6.4,M",
    ),
    ex("MWD", Absent("speed"), "IIMWD,270.0,T,262.5,M,,N,,M"),
    ex(
        "MWD",
        Rejected(ParseError::InvalidUnit(Field::WindDirection)),
        "IIMWD,270.0,X,262.5,M,12.5,N,6.4,M",
    ),
    ex("VWR", Valid, VWR),
    ex("VWR", Absent("angle"), "IIVWR,,,12.5,N,6.4,M,23.2,K"),
    ex("VWR", Absent("speed"), "IIVWR,075.0,R,,N,,M,,K"),
    ex(
        "VWR",
        Rejected(ParseError::InvalidHemisphere(Field::WindAngle)),
        "IIVWR,075.0,X,12.5,N,6.4,M,23.2,K",
    ),
    ex("MTW", Valid, MTW),
    ex("MTW", Absent("temperature"), "IIMTW,,C"),
    ex(
        "MTW",
        Rejected(ParseError::InvalidUnit(Field::Temperature)),
        "IIMTW,18.5,F",
    ),
    ex("VHW", Valid, VHW),
    ex(
        "VHW",
        Absent("heading_true"),
        "IIVHW,,T,034.4,M,05.5,N,10.2,K",
    ),
    ex(
        "VHW",
        Absent("heading_magnetic"),
        "IIVHW,054.7,T,,M,05.5,N,10.2,K",
    ),
    ex("VHW", Absent("speed"), "IIVHW,054.7,T,034.4,M,,N,,K"),
    ex(
        "VHW",
        Rejected(ParseError::InconsistentSpeed),
        "IIVHW,054.7,T,034.4,M,05.5,N,99.9,K",
    ),
    // SPEC-0010 group 3.
    ex("ROT", Valid, ROT),
    ex("ROT", Absent("rate_of_turn"), "HEROT,,A"),
    ex(
        "ROT",
        Rejected(ParseError::OutOfRange(Field::RateOfTurn)),
        "HEROT,10000.0,A",
    ),
    ex("RSA", Valid, RSA),
    ex("RSA", Absent("starboard"), "ERRSA,,A,3.5,A"),
    ex("RSA", Absent("port"), "ERRSA,-5.0,A,,"),
    ex(
        "RSA",
        Rejected(ParseError::OutOfRange(Field::RudderAngle)),
        "ERRSA,181.0,A,3.5,A",
    ),
    ex("RPM", Valid, RPM),
    ex("RPM", Absent("source"), "ERRPM,,1,740.0,50.0,A"),
    ex("RPM", Absent("number"), "ERRPM,S,,740.0,50.0,A"),
    ex("RPM", Absent("speed"), "ERRPM,S,1,,50.0,A"),
    ex("RPM", Absent("pitch"), "ERRPM,S,1,740.0,,A"),
    ex(
        "RPM",
        Rejected(ParseError::InvalidIndicator(Field::Source)),
        "ERRPM,X,1,740.0,50.0,A",
    ),
    ex("VLW", Valid, VLW),
    ex("VLW", Valid, VLW_FULL),
    ex("VLW", Absent("water_total"), "VWVLW,,N,5.6,N"),
    ex("VLW", Absent("water_since_reset"), "VWVLW,123.4,N,,N"),
    ex(
        "VLW",
        Absent("ground_total"),
        "VWVLW,123.4,N,5.6,N,,N,7.8,N",
    ),
    ex(
        "VLW",
        Absent("ground_since_reset"),
        "VWVLW,123.4,N,5.6,N,200.0,N,,N",
    ),
    ex(
        "VLW",
        Rejected(ParseError::InvalidUnit(Field::Distance)),
        "VWVLW,123.4,K,5.6,N",
    ),
    ex("DBK", Valid, DBK),
    ex("DBK", Absent("depth"), "SDDBK,,f,,M,,F"),
    ex(
        "DBK",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "SDDBK,,f,-1.0,M,,F",
    ),
    ex("GSA", Valid, GSA),
    ex("GSA", Valid, GSA_SYSTEM),
    ex(
        "GSA",
        Absent("selection"),
        "GPGSA,,3,04,05,09,12,24,,,,,,,,2.1,1.2,1.7",
    ),
    ex(
        "GSA",
        Absent("fix"),
        "GPGSA,A,,04,05,09,12,24,,,,,,,,2.1,1.2,1.7",
    ),
    ex(
        "GSA",
        Absent("pdop"),
        "GPGSA,A,3,04,05,09,12,24,,,,,,,,,1.2,1.7",
    ),
    ex(
        "GSA",
        Absent("hdop"),
        "GPGSA,A,3,04,05,09,12,24,,,,,,,,2.1,,1.7",
    ),
    ex(
        "GSA",
        Absent("vdop"),
        "GPGSA,A,3,04,05,09,12,24,,,,,,,,2.1,1.2,",
    ),
    ex("GSA", Absent("system_id"), GSA),
    ex(
        "GSA",
        Rejected(ParseError::InvalidIndicator(Field::Mode)),
        "GPGSA,X,3,04,05,09,12,24,,,,,,,,2.1,1.2,1.7",
    ),
    ex("GBS", Valid, GBS),
    ex("GBS", Valid, GBS_SYSTEM),
    ex(
        "GBS",
        Absent("time"),
        "GPGBS,,0.7,0.5,1.0,26,0.2,37.2,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("latitude_error"),
        "GPGBS,131529.00,,0.5,1.0,26,0.2,37.2,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("longitude_error"),
        "GPGBS,131529.00,0.7,,1.0,26,0.2,37.2,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("altitude_error"),
        "GPGBS,131529.00,0.7,0.5,,26,0.2,37.2,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("satellite"),
        "GPGBS,131529.00,0.7,0.5,1.0,,0.2,37.2,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("missed_detection"),
        "GPGBS,131529.00,0.7,0.5,1.0,26,,37.2,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("bias"),
        "GPGBS,131529.00,0.7,0.5,1.0,26,0.2,,20.5,1,5",
    ),
    ex(
        "GBS",
        Absent("bias_deviation"),
        "GPGBS,131529.00,0.7,0.5,1.0,26,0.2,37.2,,1,5",
    ),
    ex(
        "GBS",
        Absent("system_id"),
        "GPGBS,131529.00,0.7,0.5,1.0,26,0.2,37.2,20.5,,5",
    ),
    ex(
        "GBS",
        Absent("signal_id"),
        "GPGBS,131529.00,0.7,0.5,1.0,26,0.2,37.2,20.5,1,",
    ),
    ex(
        "GBS",
        Rejected(ParseError::OutOfRange(Field::Deviation)),
        "GPGBS,131529.00,0.7,0.5,1.0,26,,37.2,-1",
    ),
    ex("GRS", Valid, GRS),
    ex("GRS", Valid, GRS_SYSTEM),
    ex(
        "GRS",
        Absent("time"),
        "GNGRS,,1,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1,5",
    ),
    ex(
        "GRS",
        Absent("mode"),
        "GNGRS,150119,,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1,5",
    ),
    ex(
        "GRS",
        Absent("residual"),
        "GNGRS,150119,1,,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1,5",
    ),
    ex(
        "GRS",
        Absent("system_id"),
        "GNGRS,150119,1,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,,5",
    ),
    ex(
        "GRS",
        Absent("signal_id"),
        "GNGRS,150119,1,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1,",
    ),
    ex(
        "GRS",
        Rejected(ParseError::InvalidIndicator(Field::Mode)),
        "GNGRS,150119,2,1.0,,,,,,,,,,,",
    ),
    ex("GST", Valid, GST),
    ex("GST", Absent("time"), "GPGST,,1.6,2.4,1.5,87.0,2.1,1.7,3.9"),
    ex(
        "GST",
        Absent("rms"),
        "GPGST,123519.00,,2.4,1.5,87.0,2.1,1.7,3.9",
    ),
    ex(
        "GST",
        Absent("semi_major"),
        "GPGST,123519.00,1.6,,1.5,87.0,2.1,1.7,3.9",
    ),
    ex(
        "GST",
        Absent("semi_minor"),
        "GPGST,123519.00,1.6,2.4,,87.0,2.1,1.7,3.9",
    ),
    ex(
        "GST",
        Absent("orientation"),
        "GPGST,123519.00,1.6,2.4,1.5,,2.1,1.7,3.9",
    ),
    ex(
        "GST",
        Absent("latitude_deviation"),
        "GPGST,123519.00,1.6,2.4,1.5,87.0,,1.7,3.9",
    ),
    ex(
        "GST",
        Absent("longitude_deviation"),
        "GPGST,123519.00,1.6,2.4,1.5,87.0,2.1,,3.9",
    ),
    ex(
        "GST",
        Absent("altitude_deviation"),
        "GPGST,123519.00,1.6,2.4,1.5,87.0,2.1,1.7,",
    ),
    ex(
        "GST",
        Rejected(ParseError::OutOfRange(Field::Deviation)),
        "GPGST,123519.00,-1.6,2.4,1.5,87.0,2.1,1.7,3.9",
    ),
    ex("OSD", Valid, OSD),
    ex(
        "OSD",
        Absent("heading"),
        "IIOSD,,A,270.5,W,5.5,W,090.0,0.8,N",
    ),
    ex(
        "OSD",
        Absent("course"),
        "IIOSD,274.1,A,,W,5.5,W,090.0,0.8,N",
    ),
    ex(
        "OSD",
        Absent("course_reference"),
        "IIOSD,274.1,A,270.5,,5.5,W,090.0,0.8,N",
    ),
    ex("OSD", Absent("speed"), "IIOSD,274.1,A,270.5,W,,W,090.0,,N"),
    ex(
        "OSD",
        Absent("speed_reference"),
        "IIOSD,274.1,A,270.5,W,5.5,,090.0,0.8,N",
    ),
    ex("OSD", Absent("set"), "IIOSD,274.1,A,270.5,W,5.5,W,,0.8,N"),
    ex(
        "OSD",
        Absent("drift"),
        "IIOSD,274.1,A,270.5,W,5.5,W,090.0,,N",
    ),
    ex(
        "OSD",
        Rejected(ParseError::InvalidUnit(Field::Speed)),
        "IIOSD,274.1,A,270.5,W,5.5,W,090.0,0.8,X",
    ),
    ex("MDA", Valid, MDA),
    ex(
        "MDA",
        Absent("pressure"),
        "WIMDA,,I,,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("air_temperature"),
        "WIMDA,29.92,I,1.013,B,,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("water_temperature"),
        "WIMDA,29.92,I,1.013,B,21.5,C,,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("relative_humidity"),
        "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,,,14.3,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("dew_point"),
        "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("wind_direction_true"),
        "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,,T,265,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("wind_direction_magnetic"),
        "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,,M,12.0,N,6.2,M",
    ),
    ex(
        "MDA",
        Absent("wind_speed"),
        "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,,N,,M",
    ),
    ex(
        "MDA",
        Rejected(ParseError::InconsistentPressure),
        "WIMDA,29.92,I,1.100,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M",
    ),
    ex("MTA", Valid, MTA),
    ex("MTA", Absent("temperature"), "WIMTA,,C"),
    ex(
        "MTA",
        Rejected(ParseError::InvalidUnit(Field::Temperature)),
        "WIMTA,21.5,F",
    ),
    ex("VWT", Valid, VWT),
    ex("VWT", Absent("angle"), "IIVWT,,,1.0,N,0.51,M,1.85,K"),
    ex("VWT", Absent("speed"), "IIVWT,75.0,R,,N,,M,,K"),
    ex(
        "VWT",
        Rejected(ParseError::InvalidHemisphere(Field::WindAngle)),
        "IIVWT,75.0,X,1.0,N,0.51,M,1.85,K",
    ),
    ex("DBS", Valid, DBS),
    ex("DBS", Absent("depth"), "SDDBS,,f,,M,,F"),
    ex(
        "DBS",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "SDDBS,,f,-1.0,M,,F",
    ),
    ex("APB", Valid, APB),
    ex(
        "APB",
        Absent("cross_track"),
        "ECAPB,A,A,,,N,V,V,087.5,T,MARK1,090.0,T,092.0,T",
    ),
    ex(
        "APB",
        Absent("arrival_circle"),
        "ECAPB,A,A,0.25,L,N,,V,087.5,T,MARK1,090.0,T,092.0,T",
    ),
    ex(
        "APB",
        Absent("perpendicular"),
        "ECAPB,A,A,0.25,L,N,V,,087.5,T,MARK1,090.0,T,092.0,T",
    ),
    ex(
        "APB",
        Absent("bearing_origin"),
        "ECAPB,A,A,0.25,L,N,V,V,,T,MARK1,090.0,T,092.0,T",
    ),
    ex(
        "APB",
        Absent("destination"),
        "ECAPB,A,A,0.25,L,N,V,V,087.5,T,,090.0,T,092.0,T",
    ),
    ex(
        "APB",
        Absent("bearing_destination"),
        "ECAPB,A,A,0.25,L,N,V,V,087.5,T,MARK1,,T,092.0,T",
    ),
    ex(
        "APB",
        Absent("heading_to_steer"),
        "ECAPB,A,A,0.25,L,N,V,V,087.5,T,MARK1,090.0,T,,T",
    ),
    ex(
        "APB",
        Rejected(ParseError::InvalidUnit(Field::CrossTrack)),
        "ECAPB,A,A,0.25,L,K,V,V,087.5,T,MARK1,090.0,T,092.0,T",
    ),
    ex("BOD", Valid, BOD),
    ex(
        "BOD",
        Absent("bearing_true"),
        "ECBOD,,T,092.5,M,MARK2,MARK1",
    ),
    ex(
        "BOD",
        Absent("bearing_magnetic"),
        "ECBOD,085.0,T,,M,MARK2,MARK1",
    ),
    ex("BOD", Absent("destination"), "ECBOD,085.0,T,092.5,M,,MARK1"),
    ex("BOD", Absent("origin"), "ECBOD,085.0,T,092.5,M,MARK2,"),
    ex(
        "BOD",
        Rejected(ParseError::OutOfRange(Field::Bearing)),
        "ECBOD,400.0,T,092.5,M,MARK2,MARK1",
    ),
    ex("BWC", Valid, BWC),
    ex(
        "BWC",
        Absent("time"),
        "GPBWC,,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWC",
        Absent("position"),
        "GPBWC,123519,,,,,045.0,T,052.0,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWC",
        Absent("bearing_true"),
        "GPBWC,123519,4807.04,N,12217.34,W,,T,052.0,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWC",
        Absent("bearing_magnetic"),
        "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWC",
        Absent("distance"),
        "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,,N,MARK3,A",
    ),
    ex(
        "BWC",
        Absent("waypoint"),
        "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,,A",
    ),
    ex(
        "BWC",
        Absent("mode"),
        "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,",
    ),
    ex(
        "BWC",
        Rejected(ParseError::OutOfRange(Field::Distance)),
        "GPBWC,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,-1.0,N,MARK3,A",
    ),
    ex("BWR", Valid, BWR),
    ex(
        "BWR",
        Absent("time"),
        "GPBWR,,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWR",
        Absent("position"),
        "GPBWR,123519,,,,,045.0,T,052.0,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWR",
        Absent("bearing_true"),
        "GPBWR,123519,4807.04,N,12217.34,W,,T,052.0,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWR",
        Absent("bearing_magnetic"),
        "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,,M,12.5,N,MARK3,A",
    ),
    ex(
        "BWR",
        Absent("distance"),
        "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,,N,MARK3,A",
    ),
    ex(
        "BWR",
        Absent("waypoint"),
        "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,,A",
    ),
    ex(
        "BWR",
        Absent("mode"),
        "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,12.5,N,MARK3,",
    ),
    ex(
        "BWR",
        Rejected(ParseError::OutOfRange(Field::Distance)),
        "GPBWR,123519,4807.04,N,12217.34,W,045.0,T,052.0,M,-1.0,N,MARK3,A",
    ),
    ex("RMB", Valid, RMB),
    ex(
        "RMB",
        Absent("cross_track"),
        "GPRMB,A,,,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A",
    ),
    ex(
        "RMB",
        Absent("origin"),
        "GPRMB,A,0.30,R,,MARK2,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A",
    ),
    ex(
        "RMB",
        Absent("destination"),
        "GPRMB,A,0.30,R,MARK1,,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A",
    ),
    ex(
        "RMB",
        Absent("position"),
        "GPRMB,A,0.30,R,MARK1,MARK2,,,,,2.5,075.0,3.2,V,A",
    ),
    ex(
        "RMB",
        Absent("range"),
        "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,,075.0,3.2,V,A",
    ),
    ex(
        "RMB",
        Absent("bearing"),
        "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,,3.2,V,A",
    ),
    ex(
        "RMB",
        Absent("closing_velocity"),
        "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,,V,A",
    ),
    ex(
        "RMB",
        Absent("arrival"),
        "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,3.2,,A",
    ),
    ex(
        "RMB",
        Absent("mode"),
        "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,3.2,V,",
    ),
    ex(
        "RMB",
        Rejected(ParseError::InvalidNumber(Field::ClosingVelocity)),
        "GPRMB,A,0.30,R,MARK1,MARK2,4807.04,N,12217.34,W,2.5,075.0,x,V,A",
    ),
    ex("WPL", Valid, WPL),
    ex("WPL", Absent("position"), "ECWPL,,,,,MARK1"),
    ex("WPL", Absent("name"), "ECWPL,4807.04,N,12217.34,W,"),
    ex(
        "WPL",
        Rejected(ParseError::InvalidHemisphere(Field::Latitude)),
        "ECWPL,4807.04,X,12217.34,W,MARK1",
    ),
    ex("XTE", Valid, XTE),
    ex("XTE", Absent("cross_track"), "GPXTE,A,A,,,N,A"),
    ex("XTE", Absent("mode"), "GPXTE,A,A,0.15,L,N,"),
    ex(
        "XTE",
        Rejected(ParseError::InvalidIndicator(Field::Steer)),
        "GPXTE,A,A,0.15,X,N,A",
    ),
    ex("WCV", Valid, WCV),
    ex("WCV", Absent("closing_velocity"), "GPWCV,,N,MARK2,A"),
    ex("WCV", Absent("waypoint"), "GPWCV,4.2,N,,A"),
    ex("WCV", Absent("mode"), "GPWCV,4.2,N,MARK2,"),
    ex(
        "WCV",
        Rejected(ParseError::InvalidUnit(Field::ClosingVelocity)),
        "GPWCV,4.2,K,MARK2,A",
    ),
    ex("ZTG", Valid, ZTG),
    ex("ZTG", Absent("time"), "GPZTG,,014530,MARK2"),
    ex("ZTG", Absent("time_remaining"), "GPZTG,123519,,MARK2"),
    ex("ZTG", Absent("destination"), "GPZTG,123519,014530,"),
    ex(
        "ZTG",
        Rejected(ParseError::InvalidDuration),
        "GPZTG,123519,016030,MARK2",
    ),
    ex("AAM", Valid, AAM),
    ex("AAM", Absent("arrival_circle"), "GPAAM,,V,0.05,N,MARK1"),
    ex("AAM", Absent("perpendicular"), "GPAAM,V,,0.05,N,MARK1"),
    ex("AAM", Absent("radius"), "GPAAM,V,V,,N,MARK1"),
    ex("AAM", Absent("waypoint"), "GPAAM,V,V,0.05,N,"),
    ex(
        "AAM",
        Rejected(ParseError::InvalidUnit(Field::Radius)),
        "GPAAM,V,V,0.05,K,MARK1",
    ),
    ex("THS", Valid, THS),
    ex("THS", Absent("heading"), "GPTHS,,A"),
    ex(
        "THS",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "GPTHS,361.0,A",
    ),
];

/// Whether the named field of a decoded sentence is absent. Panics for a name it does not know,
/// so a new absent case needs a check here as well as an example.
fn is_absent(sentence: &Sentence, case: &str) -> bool {
    match (sentence, case) {
        (Sentence::Rmc(r), "time") => r.time.is_none(),
        (Sentence::Rmc(r), "date") => r.date.is_none(),
        (Sentence::Rmc(r), "position") => rmc_data(r).position.is_none(),
        (Sentence::Rmc(r), "speed") => rmc_data(r).speed_over_ground.is_none(),
        (Sentence::Rmc(r), "course") => rmc_data(r).course_over_ground.is_none(),
        (Sentence::Rmc(r), "variation") => rmc_data(r).magnetic_variation.is_none(),
        (Sentence::Rmc(r), "mode") => rmc_data(r).mode.is_none(),
        (Sentence::Rmc(r), "navigation_status") => rmc_data(r).navigation_status.is_none(),
        (Sentence::Gga(g), "time") => g.time.is_none(),
        (Sentence::Gga(g), "position") => g.position.is_none(),
        (Sentence::Gga(g), "quality") => g.quality.is_none(),
        (Sentence::Gga(g), "satellites") => g.satellites.is_none(),
        (Sentence::Gga(g), "hdop") => g.hdop.is_none(),
        (Sentence::Gga(g), "altitude") => g.altitude.is_none(),
        (Sentence::Gga(g), "geoid_separation") => g.geoid_separation.is_none(),
        (Sentence::Vtg(v), "course_true") => vtg_data(v).course_true.is_none(),
        (Sentence::Vtg(v), "course_magnetic") => vtg_data(v).course_magnetic.is_none(),
        (Sentence::Vtg(v), "speed") => vtg_data(v).speed_over_ground.is_none(),
        (Sentence::Vtg(v), "mode") => vtg_data(v).mode.is_none(),
        (Sentence::Hdt(h), "heading") => h.heading.is_none(),
        (Sentence::Dpt(d), "depth") => d.depth.is_none(),
        (Sentence::Dpt(d), "offset") => d.offset.is_none(),
        (Sentence::Dbt(d), "depth") => d.depth.is_none(),
        (Sentence::Gll(g), "time") => g.time.is_none(),
        (Sentence::Gll(g), "position") => gll_data(g).position.is_none(),
        (Sentence::Gll(g), "mode") => gll_data(g).mode.is_none(),
        (Sentence::Gns(g), "time") => g.time.is_none(),
        (Sentence::Gns(g), "position") => gns_data(g).position.is_none(),
        (Sentence::Gns(g), "satellites") => gns_data(g).satellites.is_none(),
        (Sentence::Gns(g), "hdop") => gns_data(g).hdop.is_none(),
        (Sentence::Gns(g), "altitude") => gns_data(g).altitude.is_none(),
        (Sentence::Gns(g), "geoid_separation") => gns_data(g).geoid_separation.is_none(),
        (Sentence::Gns(g), "navigation_status") => gns_data(g).navigation_status.is_none(),
        (Sentence::Gns(g), "differential_age") => gns_data(g).differential_age.is_none(),
        (Sentence::Gns(g), "differential_station") => gns_data(g).differential_station.is_none(),
        (Sentence::Zda(z), "time") => z.time.is_none(),
        (Sentence::Zda(z), "date") => z.date.is_none(),
        (Sentence::Zda(z), "local_zone") => z.local_zone_minutes.is_none(),
        (Sentence::Hdg(h), "heading") => h.heading.is_none(),
        (Sentence::Hdg(h), "deviation") => h.deviation.is_none(),
        (Sentence::Hdg(h), "variation") => h.variation.is_none(),
        (Sentence::Hdm(h), "heading") => h.heading.is_none(),
        (Sentence::Ths(t), "heading") => ths_data(t).heading.is_none(),
        (Sentence::Mwv(m), "angle") => mwv_data(m).angle.is_none(),
        (Sentence::Mwv(m), "reference") => mwv_data(m).reference.is_none(),
        (Sentence::Mwv(m), "speed") => mwv_data(m).speed.is_none(),
        (Sentence::Mwd(m), "direction_true") => m.direction_true.is_none(),
        (Sentence::Mwd(m), "direction_magnetic") => m.direction_magnetic.is_none(),
        (Sentence::Mwd(m), "speed") => m.speed.is_none(),
        (Sentence::Vwr(v), "angle") => v.angle.is_none(),
        (Sentence::Vwr(v), "speed") => v.speed.is_none(),
        (Sentence::Mtw(m), "temperature") => m.temperature.is_none(),
        (Sentence::Vhw(v), "heading_true") => v.heading_true.is_none(),
        (Sentence::Vhw(v), "heading_magnetic") => v.heading_magnetic.is_none(),
        (Sentence::Vhw(v), "speed") => v.speed_through_water.is_none(),
        (Sentence::Rot(r), "rate_of_turn") => rot_data(r).rate_of_turn.is_none(),
        (Sentence::Rsa(r), "starboard") => r.starboard.is_none(),
        (Sentence::Rsa(r), "port") => r.port.is_none(),
        (Sentence::Rpm(r), "source") => rpm_data(r).source.is_none(),
        (Sentence::Rpm(r), "number") => rpm_data(r).number.is_none(),
        (Sentence::Rpm(r), "speed") => rpm_data(r).speed.is_none(),
        (Sentence::Rpm(r), "pitch") => rpm_data(r).pitch.is_none(),
        (Sentence::Vlw(v), "water_total") => v.water_total.is_none(),
        (Sentence::Vlw(v), "water_since_reset") => v.water_since_reset.is_none(),
        (Sentence::Vlw(v), "ground_total") => v.ground_total.is_none(),
        (Sentence::Vlw(v), "ground_since_reset") => v.ground_since_reset.is_none(),
        (Sentence::Dbk(d), "depth") => d.depth.is_none(),
        (Sentence::Dbs(d), "depth") => d.depth.is_none(),
        (Sentence::Gsa(g), "selection") => g.selection.is_none(),
        (Sentence::Gsa(g), "fix") => g.fix.is_none(),
        (Sentence::Gsa(g), "pdop") => g.pdop.is_none(),
        (Sentence::Gsa(g), "hdop") => g.hdop.is_none(),
        (Sentence::Gsa(g), "vdop") => g.vdop.is_none(),
        (Sentence::Gsa(g), "system_id") => g.system_id.is_none(),
        (Sentence::Dtm(d), "local_datum") => d.local_datum.is_none(),
        (Sentence::Dtm(d), "subdivision") => d.subdivision.is_none(),
        (Sentence::Dtm(d), "latitude_offset") => d.latitude_offset.is_none(),
        (Sentence::Dtm(d), "longitude_offset") => d.longitude_offset.is_none(),
        (Sentence::Dtm(d), "altitude_offset") => d.altitude_offset.is_none(),
        (Sentence::Dtm(d), "reference_datum") => d.reference_datum.is_none(),
        (Sentence::Vbw(v), "water_longitudinal") => v.water_longitudinal.is_none(),
        (Sentence::Vbw(v), "water_transverse") => v.water_transverse.is_none(),
        (Sentence::Vbw(v), "ground_longitudinal") => v.ground_longitudinal.is_none(),
        (Sentence::Vbw(v), "ground_transverse") => v.ground_transverse.is_none(),
        (Sentence::Vbw(v), "stern_water_transverse") => v.stern_water_transverse.is_none(),
        (Sentence::Vbw(v), "stern_ground_transverse") => v.stern_ground_transverse.is_none(),
        (Sentence::Ttm(t), "number") => t.number.is_none(),
        (Sentence::Ttm(t), "distance") => t.distance.is_none(),
        (Sentence::Ttm(t), "bearing") => t.bearing.is_none(),
        (Sentence::Ttm(t), "speed") => t.speed.is_none(),
        (Sentence::Ttm(t), "course") => t.course.is_none(),
        (Sentence::Ttm(t), "cpa") => t.cpa.is_none(),
        (Sentence::Ttm(t), "time_to_cpa") => t.time_to_cpa.is_none(),
        (Sentence::Ttm(t), "name") => t.name.is_none(),
        (Sentence::Ttm(t), "status") => t.status.is_none(),
        (Sentence::Ttm(t), "time") => t.time.is_none(),
        (Sentence::Ttm(t), "acquisition") => t.acquisition.is_none(),
        (Sentence::Tll(t), "number") => t.number.is_none(),
        (Sentence::Tll(t), "position") => t.position.is_none(),
        (Sentence::Tll(t), "name") => t.name.is_none(),
        (Sentence::Tll(t), "time") => t.time.is_none(),
        (Sentence::Tll(t), "status") => t.status.is_none(),
        (Sentence::Tlb(t), "number") => t.targets.iter().all(|x| x.number.is_none()),
        (Sentence::Tlb(t), "label") => t.targets.iter().all(|x| x.label.is_none()),
        (Sentence::Alf(x), "total") => x.total_sentences.is_none(),
        (Sentence::Alf(x), "number") => x.number.is_none(),
        (Sentence::Alf(x), "message_id") => x.message_id.is_none(),
        (Sentence::Alf(x), "time") => x.time.is_none(),
        (Sentence::Alf(x), "category") => x.category.is_none(),
        (Sentence::Alf(x), "priority") => x.priority.is_none(),
        (Sentence::Alf(x), "state") => x.state.is_none(),
        (Sentence::Alf(x), "manufacturer") => x.alert.manufacturer.is_none(),
        (Sentence::Alf(x), "identifier") => x.alert.identifier.is_none(),
        (Sentence::Alf(x), "instance") => x.alert.instance.is_none(),
        (Sentence::Alf(x), "revision") => x.revision.is_none(),
        (Sentence::Alf(x), "escalation") => x.escalation.is_none(),
        (Sentence::Alf(x), "text") => x.text.is_none(),
        (Sentence::Alc(x), "total") => x.total_sentences.is_none(),
        (Sentence::Alc(x), "number") => x.number.is_none(),
        (Sentence::Alc(x), "message_id") => x.message_id.is_none(),
        (Sentence::Alc(x), "manufacturer") => x
            .entries
            .first()
            .is_some_and(|e| e.alert.manufacturer.is_none()),
        (Sentence::Alc(x), "identifier") => x
            .entries
            .first()
            .is_some_and(|e| e.alert.identifier.is_none()),
        (Sentence::Alc(x), "instance") => x
            .entries
            .first()
            .is_some_and(|e| e.alert.instance.is_none()),
        (Sentence::Alc(x), "revision") => x.entries.first().is_some_and(|e| e.revision.is_none()),
        (Sentence::Arc(x), "time") => x.time.is_none(),
        (Sentence::Arc(x), "manufacturer") => x.alert.manufacturer.is_none(),
        (Sentence::Arc(x), "identifier") => x.alert.identifier.is_none(),
        (Sentence::Arc(x), "instance") => x.alert.instance.is_none(),
        (Sentence::Arc(x), "command") => x.command.is_none(),
        (Sentence::Acn(x), "time") => x.time.is_none(),
        (Sentence::Acn(x), "manufacturer") => x.alert.manufacturer.is_none(),
        (Sentence::Acn(x), "identifier") => x.alert.identifier.is_none(),
        (Sentence::Acn(x), "instance") => x.alert.instance.is_none(),
        (Sentence::Acn(x), "command") => x.command.is_none(),
        (Sentence::Acn(x), "status_flag") => x.status_flag.is_none(),
        (Sentence::Ala(x), "time") => x.time.is_none(),
        (Sentence::Ala(x), "system") => x.system.is_none(),
        (Sentence::Ala(x), "subsystem") => x.subsystem.is_none(),
        (Sentence::Ala(x), "instance") => x.instance.is_none(),
        (Sentence::Ala(x), "type") => x.alarm_type.is_none(),
        (Sentence::Ala(x), "condition") => x.condition.is_none(),
        (Sentence::Ala(x), "acknowledge_state") => x.acknowledge_state.is_none(),
        (Sentence::Ala(x), "message") => x.message.is_none(),
        (Sentence::Hsc(x), "heading_true") => x.heading_true.is_none(),
        (Sentence::Hsc(x), "heading_magnetic") => x.heading_magnetic.is_none(),
        (Sentence::Vpw(x), "speed") => x.speed.is_none(),
        (Sentence::Rsd(x), "origin1_range") => x.origins[0].range.is_none(),
        (Sentence::Rsd(x), "origin1_bearing") => x.origins[0].bearing.is_none(),
        (Sentence::Rsd(x), "marker1") => x.origins[0].marker_range.is_none(),
        (Sentence::Rsd(x), "line1") => x.origins[0].marker_bearing.is_none(),
        (Sentence::Rsd(x), "origin2_range") => x.origins[1].range.is_none(),
        (Sentence::Rsd(x), "origin2_bearing") => x.origins[1].bearing.is_none(),
        (Sentence::Rsd(x), "marker2") => x.origins[1].marker_range.is_none(),
        (Sentence::Rsd(x), "line2") => x.origins[1].marker_bearing.is_none(),
        (Sentence::Rsd(x), "cursor_range") => x.cursor_range.is_none(),
        (Sentence::Rsd(x), "cursor_bearing") => x.cursor_bearing.is_none(),
        (Sentence::Rsd(x), "range_scale") => x.range_scale.is_none(),
        (Sentence::Rsd(x), "orientation") => x.orientation.is_none(),
        (Sentence::Msk(x), "frequency") => x.frequency.is_none(),
        (Sentence::Msk(x), "frequency_mode") => x.frequency_mode.is_none(),
        (Sentence::Msk(x), "bit_rate") => x.bit_rate.is_none(),
        (Sentence::Msk(x), "bit_rate_mode") => x.bit_rate_mode.is_none(),
        (Sentence::Msk(x), "status_interval") => x.status_interval.is_none(),
        (Sentence::Mss(x), "signal_strength") => x.signal_strength.is_none(),
        (Sentence::Mss(x), "snr") => x.snr.is_none(),
        (Sentence::Mss(x), "frequency") => x.frequency.is_none(),
        (Sentence::Mss(x), "bit_rate") => x.bit_rate.is_none(),
        (Sentence::Mss(x), "channel") => x.channel.is_none(),
        (Sentence::Alm(x), "total") => x.total.is_none(),
        (Sentence::Alm(x), "number") => x.number.is_none(),
        (Sentence::Alm(x), "satellite") => x.satellite.is_none(),
        (Sentence::Alm(x), "week") => x.week.is_none(),
        (Sentence::Alm(x), "health") => x.health.is_none(),
        (Sentence::Alm(x), "eccentricity") => x.eccentricity.is_none(),
        (Sentence::Alm(x), "reference_time") => x.reference_time.is_none(),
        (Sentence::Alm(x), "inclination") => x.inclination.is_none(),
        (Sentence::Alm(x), "ascension_rate") => x.ascension_rate.is_none(),
        (Sentence::Alm(x), "sqrt_semi_major_axis") => x.sqrt_semi_major_axis.is_none(),
        (Sentence::Alm(x), "argument_of_perigee") => x.argument_of_perigee.is_none(),
        (Sentence::Alm(x), "ascension_node") => x.ascension_node.is_none(),
        (Sentence::Alm(x), "mean_anomaly") => x.mean_anomaly.is_none(),
        (Sentence::Alm(x), "clock_f0") => x.clock_f0.is_none(),
        (Sentence::Alm(x), "clock_f1") => x.clock_f1.is_none(),
        (Sentence::Stn(x), "number") => x.number.is_none(),
        (Sentence::Fsi(x), "transmit") => x.transmit.is_none(),
        (Sentence::Fsi(x), "receive") => x.receive.is_none(),
        (Sentence::Fsi(x), "mode") => x.mode.is_none(),
        (Sentence::Fsi(x), "power") => x.power.is_none(),
        (Sentence::Sfi(x), "total") => x.total.is_none(),
        (Sentence::Sfi(x), "number") => x.number.is_none(),
        (Sentence::Sfi(x), "frequency") => {
            x.channels.first().is_some_and(|c| c.frequency.is_none())
        }
        (Sentence::Sfi(x), "mode") => x.channels.first().is_some_and(|c| c.mode.is_none()),
        (Sentence::Apa(x), "cross_track") => {
            matches!(&x.status, Validity::Valid(d) if d.cross_track.is_none())
        }
        (Sentence::Apa(x), "arrival_circle_entered") => {
            matches!(&x.status, Validity::Valid(d) if d.arrival_circle_entered.is_none())
        }
        (Sentence::Apa(x), "perpendicular_passed") => {
            matches!(&x.status, Validity::Valid(d) if d.perpendicular_passed.is_none())
        }
        (Sentence::Apa(x), "bearing_origin_to_destination") => {
            matches!(&x.status, Validity::Valid(d) if d.bearing_origin_to_destination.is_none())
        }
        (Sentence::Apa(x), "destination") => {
            matches!(&x.status, Validity::Valid(d) if d.destination.is_none())
        }
        (Sentence::Bec(x), "time") => matches!(&x.status, Validity::Valid(d) if d.time.is_none()),
        (Sentence::Bec(x), "position") => {
            matches!(&x.status, Validity::Valid(d) if d.position.is_none())
        }
        (Sentence::Bec(x), "bearing_true") => {
            matches!(&x.status, Validity::Valid(d) if d.bearing_true.is_none())
        }
        (Sentence::Bec(x), "bearing_magnetic") => {
            matches!(&x.status, Validity::Valid(d) if d.bearing_magnetic.is_none())
        }
        (Sentence::Bec(x), "distance") => {
            matches!(&x.status, Validity::Valid(d) if d.distance.is_none())
        }
        (Sentence::Bec(x), "waypoint") => {
            matches!(&x.status, Validity::Valid(d) if d.waypoint.is_none())
        }
        (Sentence::Xtr(x), "cross_track") => x.cross_track.is_none(),
        (Sentence::Zfo(x), "time") => x.time.is_none(),
        (Sentence::Zfo(x), "elapsed") => x.elapsed.is_none(),
        (Sentence::Zfo(x), "origin") => x.origin.is_none(),
        (Sentence::Gtd(x), "time_differences") => x.time_differences.iter().all(Option::is_none),
        (Sentence::Rma(x), "position") => {
            matches!(&x.status, Validity::Valid(d) if d.position.is_none())
        }
        (Sentence::Rma(x), "time_difference_a") => {
            matches!(&x.status, Validity::Valid(d) if d.time_difference_a.is_none())
        }
        (Sentence::Rma(x), "time_difference_b") => {
            matches!(&x.status, Validity::Valid(d) if d.time_difference_b.is_none())
        }
        (Sentence::Rma(x), "speed_over_ground") => {
            matches!(&x.status, Validity::Valid(d) if d.speed_over_ground.is_none())
        }
        (Sentence::Rma(x), "course_over_ground") => {
            matches!(&x.status, Validity::Valid(d) if d.course_over_ground.is_none())
        }
        (Sentence::Rma(x), "magnetic_variation") => {
            matches!(&x.status, Validity::Valid(d) if d.magnetic_variation.is_none())
        }
        (Sentence::Trf(x), "time") => matches!(&x.status, Validity::Valid(d) if d.time.is_none()),
        (Sentence::Trf(x), "date") => matches!(&x.status, Validity::Valid(d) if d.date.is_none()),
        (Sentence::Trf(x), "position") => {
            matches!(&x.status, Validity::Valid(d) if d.position.is_none())
        }
        (Sentence::Trf(x), "elevation") => {
            matches!(&x.status, Validity::Valid(d) if d.elevation.is_none())
        }
        (Sentence::Trf(x), "iterations") => {
            matches!(&x.status, Validity::Valid(d) if d.iterations.is_none())
        }
        (Sentence::Trf(x), "doppler_intervals") => {
            matches!(&x.status, Validity::Valid(d) if d.doppler_intervals.is_none())
        }
        (Sentence::Trf(x), "update_distance") => {
            matches!(&x.status, Validity::Valid(d) if d.update_distance.is_none())
        }
        (Sentence::Trf(x), "satellite") => {
            matches!(&x.status, Validity::Valid(d) if d.satellite.is_none())
        }
        (Sentence::Glc(x), "repetition_interval") => x.repetition_interval.is_none(),
        (Sentence::Glc(x), "master_arrival") => x.master_arrival.is_none(),
        (Sentence::Glc(x), "master_status") => x.master_status.is_none(),
        (Sentence::Glc(x), "differences") => {
            x.differences.iter().all(|d| d.time_difference.is_none())
        }
        (Sentence::Lcd(x), "repetition_interval") => x.repetition_interval.is_none(),
        (Sentence::Lcd(x), "master_snr") => x.master_snr.is_none(),
        (Sentence::Lcd(x), "master_ecd") => x.master_ecd.is_none(),
        (Sentence::Lcd(x), "stations") => x.stations.iter().flatten().all(Option::is_none),
        (Sentence::Oln(x), "pairs") => x
            .pairs
            .iter()
            .all(|p| p.pair.is_none() && p.values.iter().all(Option::is_none)),
        (Sentence::Dcn(x), "chain") => x.chain.is_none(),
        (Sentence::Dcn(x), "lines") => [&x.red, &x.green, &x.purple]
            .iter()
            .all(|l| l.position_line.is_none()),
        (Sentence::Dcn(x), "uncertainty") => x.uncertainty.is_none(),
        (Sentence::Dcn(x), "basis") => x.basis.is_none(),
        (Sentence::Gxa(x), "time") => x.time.is_none(),
        (Sentence::Gxa(x), "position") => x.position.is_none(),
        (Sentence::Gxa(x), "waypoint") => x.waypoint.is_none(),
        (Sentence::Gxa(x), "satellite") => x.satellite.is_none(),
        (Sentence::Hfb(x), "footrope") => x.footrope.is_none(),
        (Sentence::Hfb(x), "bottom") => x.bottom.is_none(),
        (Sentence::Its(x), "distance") => x.distance.is_none(),
        (Sentence::Tds(x), "distance") => x.distance.is_none(),
        (Sentence::Tfi(x), "first") => x.first.is_none(),
        (Sentence::Tfi(x), "second") => x.second.is_none(),
        (Sentence::Tfi(x), "third") => x.third.is_none(),
        (Sentence::Tpc(x), "across") => x.across.is_none(),
        (Sentence::Tpc(x), "along") => x.along.is_none(),
        (Sentence::Tpc(x), "depth") => x.depth.is_none(),
        (Sentence::Tpr(x), "range") => x.range.is_none(),
        (Sentence::Tpr(x), "bearing") => x.bearing.is_none(),
        (Sentence::Tpr(x), "depth") => x.depth.is_none(),
        (Sentence::Tpt(x), "range") => x.range.is_none(),
        (Sentence::Tpt(x), "bearing") => x.bearing.is_none(),
        (Sentence::Tpt(x), "depth") => x.depth.is_none(),
        (Sentence::Gbs(g), "time") => g.time.is_none(),
        (Sentence::Gbs(g), "latitude_error") => g.latitude_error.is_none(),
        (Sentence::Gbs(g), "longitude_error") => g.longitude_error.is_none(),
        (Sentence::Gbs(g), "altitude_error") => g.altitude_error.is_none(),
        (Sentence::Gbs(g), "satellite") => g.satellite.is_none(),
        (Sentence::Gbs(g), "missed_detection") => g.missed_detection.is_none(),
        (Sentence::Gbs(g), "bias") => g.bias.is_none(),
        (Sentence::Gbs(g), "bias_deviation") => g.bias_deviation.is_none(),
        (Sentence::Gbs(g), "system_id") => g.system_id.is_none(),
        (Sentence::Gbs(g), "signal_id") => g.signal_id.is_none(),
        (Sentence::Grs(g), "time") => g.time.is_none(),
        (Sentence::Grs(g), "mode") => g.mode.is_none(),
        (Sentence::Grs(g), "system_id") => g.system_id.is_none(),
        (Sentence::Grs(g), "signal_id") => g.signal_id.is_none(),
        (Sentence::Grs(g), "residual") => g.residuals[0].is_none(),
        (Sentence::Gst(g), "time") => g.time.is_none(),
        (Sentence::Gst(g), "rms") => g.rms.is_none(),
        (Sentence::Gst(g), "semi_major") => g.semi_major.is_none(),
        (Sentence::Gst(g), "semi_minor") => g.semi_minor.is_none(),
        (Sentence::Gst(g), "orientation") => g.orientation.is_none(),
        (Sentence::Gst(g), "latitude_deviation") => g.latitude_deviation.is_none(),
        (Sentence::Gst(g), "longitude_deviation") => g.longitude_deviation.is_none(),
        (Sentence::Gst(g), "altitude_deviation") => g.altitude_deviation.is_none(),
        (Sentence::Osd(o), "heading") => o.heading.is_none(),
        (Sentence::Osd(o), "course") => o.course.is_none(),
        (Sentence::Osd(o), "course_reference") => o.course_reference.is_none(),
        (Sentence::Osd(o), "speed") => o.speed.is_none(),
        (Sentence::Osd(o), "speed_reference") => o.speed_reference.is_none(),
        (Sentence::Osd(o), "set") => o.set.is_none(),
        (Sentence::Osd(o), "drift") => o.drift.is_none(),
        (Sentence::Apb(a), "cross_track") => valid(&a.status).cross_track.is_none(),
        (Sentence::Apb(a), "arrival_circle") => valid(&a.status).arrival_circle_entered.is_none(),
        (Sentence::Apb(a), "perpendicular") => valid(&a.status).perpendicular_passed.is_none(),
        (Sentence::Apb(a), "bearing_origin") => {
            valid(&a.status).bearing_origin_to_destination.is_none()
        }
        (Sentence::Apb(a), "destination") => valid(&a.status).destination.is_none(),
        (Sentence::Apb(a), "bearing_destination") => {
            valid(&a.status).bearing_to_destination.is_none()
        }
        (Sentence::Apb(a), "heading_to_steer") => valid(&a.status).heading_to_steer.is_none(),
        (Sentence::Bod(b), "bearing_true") => b.bearing_true.is_none(),
        (Sentence::Bod(b), "bearing_magnetic") => b.bearing_magnetic.is_none(),
        (Sentence::Bod(b), "destination") => b.destination.is_none(),
        (Sentence::Bod(b), "origin") => b.origin.is_none(),
        (Sentence::Bwc(b), case) => waypoint_bearing_absent(valid(&b.status), case),
        (Sentence::Bwr(b), case) => waypoint_bearing_absent(valid(&b.status), case),
        (Sentence::Rmb(r), "cross_track") => valid(&r.status).cross_track.is_none(),
        (Sentence::Rmb(r), "origin") => valid(&r.status).origin.is_none(),
        (Sentence::Rmb(r), "destination") => valid(&r.status).destination.is_none(),
        (Sentence::Rmb(r), "position") => valid(&r.status).destination_position.is_none(),
        (Sentence::Rmb(r), "range") => valid(&r.status).range.is_none(),
        (Sentence::Rmb(r), "bearing") => valid(&r.status).bearing.is_none(),
        (Sentence::Rmb(r), "closing_velocity") => valid(&r.status).closing_velocity.is_none(),
        (Sentence::Rmb(r), "arrival") => valid(&r.status).arrival.is_none(),
        (Sentence::Rmb(r), "mode") => valid(&r.status).mode.is_none(),
        (Sentence::Wpl(w), "position") => w.position.is_none(),
        (Sentence::Wpl(w), "name") => w.name.is_none(),
        (Sentence::Xte(x), "cross_track") => valid(&x.status).cross_track.is_none(),
        (Sentence::Xte(x), "mode") => valid(&x.status).mode.is_none(),
        (Sentence::Wcv(w), "closing_velocity") => valid(&w.status).closing_velocity.is_none(),
        (Sentence::Wcv(w), "waypoint") => valid(&w.status).waypoint.is_none(),
        (Sentence::Wcv(w), "mode") => valid(&w.status).mode.is_none(),
        (Sentence::Ztg(z), "time") => z.time.is_none(),
        (Sentence::Ztg(z), "time_remaining") => z.time_remaining.is_none(),
        (Sentence::Ztg(z), "destination") => z.destination.is_none(),
        (Sentence::Aam(a), "arrival_circle") => a.arrival_circle_entered.is_none(),
        (Sentence::Aam(a), "perpendicular") => a.perpendicular_passed.is_none(),
        (Sentence::Aam(a), "radius") => a.radius.is_none(),
        (Sentence::Aam(a), "waypoint") => a.waypoint.is_none(),
        (Sentence::Mda(m), "pressure") => m.pressure.is_none(),
        (Sentence::Mda(m), "air_temperature") => m.air_temperature.is_none(),
        (Sentence::Mda(m), "water_temperature") => m.water_temperature.is_none(),
        (Sentence::Mda(m), "relative_humidity") => m.relative_humidity.is_none(),
        (Sentence::Mda(m), "dew_point") => m.dew_point.is_none(),
        (Sentence::Mda(m), "wind_direction_true") => m.wind_direction_true.is_none(),
        (Sentence::Mda(m), "wind_direction_magnetic") => m.wind_direction_magnetic.is_none(),
        (Sentence::Mda(m), "wind_speed") => m.wind_speed.is_none(),
        (Sentence::Mta(m), "temperature") => m.temperature.is_none(),
        (Sentence::Vwt(v), "angle") => v.angle.is_none(),
        (Sentence::Vwt(v), "speed") => v.speed.is_none(),
        (Sentence::Bww(b), "bearing_true") => b.bearing_true.is_none(),
        (Sentence::Bww(b), "bearing_magnetic") => b.bearing_magnetic.is_none(),
        (Sentence::Bww(b), "destination") => b.destination.is_none(),
        (Sentence::Bww(b), "origin") => b.origin.is_none(),
        (Sentence::Wnc(w), "distance") => w.distance.is_none(),
        (Sentence::Wnc(w), "destination") => w.destination.is_none(),
        (Sentence::Wnc(w), "origin") => w.origin.is_none(),
        (Sentence::Vdr(v), "set_true") => v.set_true.is_none(),
        (Sentence::Vdr(v), "set_magnetic") => v.set_magnetic.is_none(),
        (Sentence::Vdr(v), "drift") => v.drift.is_none(),
        (Sentence::Apb(a), "mode") => valid(&a.status).mode.is_none(),
        (Sentence::Mda(m), "absolute_humidity") => m.absolute_humidity.is_none(),
        (Sentence::Wdc(w), "distance") => w.distance.is_none(),
        (Sentence::Wdc(w), "waypoint") => w.waypoint.is_none(),
        (Sentence::Wdr(w), "distance") => w.distance.is_none(),
        (Sentence::Wdr(w), "waypoint") => w.waypoint.is_none(),
        (Sentence::Wfm(w), "following_route") => w.following_route.is_none(),
        (Sentence::Gsv(g), "satellites_in_view") => g.satellites_in_view.is_none(),
        (Sentence::Gsv(g), "satellite_id") => g.satellites.first().is_some_and(|s| s.id.is_none()),
        (Sentence::Gsv(g), "elevation") => {
            g.satellites.first().is_some_and(|s| s.elevation.is_none())
        }
        (Sentence::Gsv(g), "azimuth") => g.satellites.first().is_some_and(|s| s.azimuth.is_none()),
        (Sentence::Gsv(g), "snr") => g.satellites.first().is_some_and(|s| s.snr_db.is_none()),
        (Sentence::Gsv(g), "signal_id") => g.signal_id.is_none(),
        (Sentence::Rte(r), "mode") => r.mode.is_none(),
        (Sentence::Rte(r), "route_id") => r.route_id.is_none(),
        (Sentence::Txt(t), "text_id") => t.text_id.is_none(),
        (Sentence::Txt(t), "text") => t.text.is_none(),
        (Sentence::Vdm(v), "sequence") => v.sequence.is_none(),
        (Sentence::Vdm(v), "channel") => v.channel.is_none(),
        (Sentence::Alr(a), "time") => a.time.is_none(),
        (Sentence::Alr(a), "alarm") => a.alarm.is_none(),
        (Sentence::Alr(a), "condition") => a.threshold_exceeded.is_none(),
        (Sentence::Alr(a), "acknowledge") => a.acknowledged.is_none(),
        (Sentence::Alr(a), "text") => a.text.is_none(),
        (Sentence::Ack(a), "alarm") => a.alarm.is_none(),
        (Sentence::Dsc(d), "format") => d.format_code.is_none(),
        (Sentence::Dsc(d), "address") => d.address.is_none(),
        (Sentence::Dsc(d), "category") => d.category_code.is_none(),
        (Sentence::Dsc(d), "first") => d.first_code.is_none(),
        (Sentence::Dsc(d), "second") => d.second_code.is_none(),
        (Sentence::Dsc(d), "position") => d.position_field.is_none(),
        (Sentence::Dsc(d), "time") => d.time_field.is_none(),
        (Sentence::Dsc(d), "distress_mmsi") => d.distress_mmsi.is_none(),
        (Sentence::Dsc(d), "nature") => d.nature_code.is_none(),
        (Sentence::Dsc(d), "end") => d.end_of_sequence.is_none(),
        (Sentence::Dse(d), "flag") => d.flag.is_none(),
        (Sentence::Dse(d), "address") => d.address.is_none(),
        (Sentence::Pgrme(p), "horizontal") => p.horizontal.is_none(),
        (Sentence::Pgrme(p), "vertical") => p.vertical.is_none(),
        (Sentence::Pgrme(p), "spherical") => p.spherical.is_none(),
        (Sentence::Pgrmm(x), "datum") => x.datum.is_none(),
        (Sentence::Pnkep01(x), "target_speed") => x.target_speed.is_none(),
        (Sentence::Pnkep02(x), "next_tack_course") => x.next_tack_course.is_none(),
        (Sentence::Pnkep03(x), "optimum_angle") => x.optimum_angle.is_none(),
        (Sentence::Pnkep03(x), "upwind_performance") => x.upwind_performance.is_none(),
        (Sentence::Pnkep03(x), "downwind_performance") => x.downwind_performance.is_none(),
        (Sentence::Prdid(x), "pitch") => x.pitch.is_none(),
        (Sentence::Prdid(x), "roll") => x.roll.is_none(),
        (Sentence::Prdid(x), "heading") => x.heading.is_none(),
        (Sentence::Phtro(x), "pitch") => x.pitch.is_none(),
        (Sentence::Phtro(x), "roll") => x.roll.is_none(),
        (Sentence::Pskpdpt(x), "depth") => x.depth.is_none(),
        (Sentence::Pskpdpt(x), "offset") => x.offset.is_none(),
        (Sentence::Pskpdpt(x), "range") => x.range.is_none(),
        (Sentence::Pskpdpt(x), "echo_strength") => x.echo_strength.is_none(),
        (Sentence::Pskpdpt(x), "channel") => x.channel.is_none(),
        (Sentence::Pskpdpt(x), "location") => x.location.is_none(),
        (Sentence::Psxn20(x), "position_quality") => x.position_quality.is_none(),
        (Sentence::Psxn20(x), "height_quality") => x.height_quality.is_none(),
        (Sentence::Psxn20(x), "heading_quality") => x.heading_quality.is_none(),
        (Sentence::Psxn20(x), "attitude_quality") => x.attitude_quality.is_none(),
        (Sentence::Psxn23(x), "roll") => x.roll.is_none(),
        (Sentence::Psxn23(x), "pitch") => x.pitch.is_none(),
        (Sentence::Psxn23(x), "heading") => x.heading.is_none(),
        (Sentence::Psxn23(x), "heave") => x.heave.is_none(),
        (Sentence::Ptnlavr(x), "time") => x.time.is_none(),
        (Sentence::Ptnlavr(x), "yaw") => x.yaw.is_none(),
        (Sentence::Ptnlavr(x), "tilt") => x.tilt.is_none(),
        (Sentence::Ptnlavr(x), "roll") => x.roll.is_none(),
        (Sentence::Ptnlavr(x), "baseline") => x.baseline.is_none(),
        (Sentence::Ptnlavr(x), "quality") => x.quality.is_none(),
        (Sentence::Ptnlavr(x), "pdop") => x.pdop.is_none(),
        (Sentence::Ptnlavr(x), "satellites") => x.satellites.is_none(),
        (Sentence::Pfecatt(x), "heading") => x.heading.is_none(),
        (Sentence::Pfecatt(x), "pitch") => x.pitch.is_none(),
        (Sentence::Pfecatt(x), "roll") => x.roll.is_none(),
        (Sentence::Pfechve(x), "heave") => matches!(&x.heave, Validity::Valid(None)),
        (Sentence::Pgrmz(p), "altitude") => p.altitude.is_none(),
        (Sentence::Pgrmz(p), "fix") => p.fix.is_none(),
        (Sentence::Pashr(p), "time") => p.time.is_none(),
        (Sentence::Pashr(p), "heading") => p.heading.is_none(),
        (Sentence::Pashr(p), "roll") => p.roll.is_none(),
        (Sentence::Pashr(p), "pitch") => p.pitch.is_none(),
        (Sentence::Pashr(p), "heave") => p.heave.is_none(),
        (Sentence::Pashr(p), "roll_accuracy") => p.roll_accuracy.is_none(),
        (Sentence::Pashr(p), "pitch_accuracy") => p.pitch_accuracy.is_none(),
        (Sentence::Pashr(p), "heading_accuracy") => p.heading_accuracy.is_none(),
        (Sentence::Pashr(p), "aiding") => p.aiding.is_none(),
        (Sentence::Pashr(p), "imu") => p.imu.is_none(),
        (Sentence::Xdr(x), "type") => x.groups.first().is_some_and(|g| g.kind.is_none()),
        (Sentence::Xdr(x), "value") => x.groups.first().is_some_and(|g| g.value.is_none()),
        (Sentence::Xdr(x), "unit") => x.groups.first().is_some_and(|g| g.unit.is_none()),
        (Sentence::Xdr(x), "name") => x.groups.first().is_some_and(|g| g.name.is_none()),
        _ => panic!(
            "no absent-field check for {} / {case}",
            sentence.sentence_type()
        ),
    }
}

#[test]
fn every_supported_sentence_has_examples() {
    assert!(
        SUPPORTED.len() >= 86,
        "the table lost entries: {}",
        SUPPORTED.len()
    );

    // No duplicate entries, no example for a type that is not in the table.
    for (i, entry) in SUPPORTED.iter().enumerate() {
        assert!(
            SUPPORTED[i + 1..]
                .iter()
                .all(|e| e.sentence_type != entry.sentence_type),
            "{} is listed twice",
            entry.sentence_type
        );
    }
    for example in CORPUS {
        assert!(
            SUPPORTED
                .iter()
                .any(|e| e.sentence_type == example.sentence_type),
            "example for {} which is not in SUPPORTED: {}",
            example.sentence_type,
            example.body
        );
    }

    for entry in SUPPORTED {
        let own: Vec<&Example> = CORPUS
            .iter()
            .filter(|e| e.sentence_type == entry.sentence_type)
            .collect();

        assert!(
            own.iter().any(|e| matches!(e.kind, Valid)),
            "{}: no valid example",
            entry.sentence_type
        );
        assert!(
            own.iter().any(|e| matches!(e.kind, Rejected(_))),
            "{}: no rejected example",
            entry.sentence_type
        );
        for case in entry.absent_cases {
            assert!(
                own.iter()
                    .any(|e| matches!(e.kind, Absent(name) if name == *case)),
                "{}: no example with {case} absent",
                entry.sentence_type
            );
        }
        // An example may not name an absent case the table does not document.
        for e in &own {
            if let Absent(name) = e.kind {
                assert!(
                    entry.absent_cases.contains(&name),
                    "{}: example for undocumented absent case {name}",
                    entry.sentence_type
                );
            }
        }

        // `parse` handles the entry: valid and absent examples decode to this very type, absent
        // examples really have the field absent, rejected examples fail with the stated error.
        for e in own {
            let result = parse_body(e.body);
            match e.kind {
                Valid => {
                    let s = result.unwrap_or_else(|err| panic!("{}: {err:?}", e.body));
                    assert_eq!(s.sentence_type(), entry.sentence_type, "{}", e.body);
                }
                Absent(case) => {
                    let s = result.unwrap_or_else(|err| panic!("{}: {err:?}", e.body));
                    assert_eq!(s.sentence_type(), entry.sentence_type, "{}", e.body);
                    assert!(is_absent(&s, case), "{}: {case} should be absent", e.body);
                }
                Rejected(expected) => assert_eq!(result, Err(expected), "{}", e.body),
            }
        }
    }
}

// --- Cases found while implementing (criteria 16 to 19) ---------------------------------------
//
// The spec did not name these. Each fills a gap that would otherwise let a wrong value through or
// reject a right one, and each is a criterion in the spec.

#[test]
fn rmc_status_other_than_a_is_void() {
    // Only `A` says the data is good; an empty, lower-case or unknown status is not used.
    for status in ["V", "", "X", "a", "AA", "1"] {
        let r = rmc(&body("GPRMC", &RMC_FIELDS, &[(1, status)]));
        assert_eq!(r.status, Validity::Void, "status {status:?}");
        assert!(r.time.is_some() && r.date.is_some(), "status {status:?}");
    }
    assert!(matches!(rmc(RMC).status, Validity::Valid(_)));
}

#[test]
fn gga_whole_number_fields_and_hdop() {
    for (index, field) in [(5, Field::Quality), (6, Field::Satellites)] {
        let parse_with = |text: &str| parse_body(&body("GPGGA", &GGA_FIELDS, &[(index, text)]));
        // A sign, a fraction, an exponent or a space is not a whole number.
        for bad in ["1.5", "-1", "+1", "1e1", " 1", "1 "] {
            assert_eq!(
                parse_with(bad),
                Err(ParseError::InvalidNumber(field)),
                "{bad:?}"
            );
        }
        // More than a byte is rejected, never saturated.
        for big in ["256", "300", "9999999999"] {
            assert_eq!(
                parse_with(big),
                Err(ParseError::OutOfRange(field)),
                "{big:?}"
            );
        }
        assert!(parse_with("255").is_ok());
    }
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(7, "-0.9")])),
        Err(ParseError::OutOfRange(Field::Hdop))
    );
    assert_eq!(
        gga(&body("GPGGA", &GGA_FIELDS, &[(7, "0")])).hdop,
        Some(0.0)
    );
}

#[test]
fn gga_unit_letter_is_checked_even_when_the_value_is_empty() {
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(8, ""), (9, "F")])),
        Err(ParseError::InvalidUnit(Field::Altitude))
    );
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(10, ""), (11, "X")])),
        Err(ParseError::InvalidUnit(Field::GeoidSeparation))
    );
    // An empty value with an empty or the right letter is just absent.
    for letter in ["", "M"] {
        let g = gga(&body("GPGGA", &GGA_FIELDS, &[(8, ""), (9, letter)]));
        assert_eq!(g.altitude, None);
    }
}

#[test]
fn gga_no_fix_does_not_read_the_position_fields() {
    let g = gga(&body(
        "GPGGA",
        &GGA_FIELDS,
        &[(1, "garbage"), (2, "?"), (5, "0")],
    ));
    assert_eq!(g.quality, Some(FixQuality::NoFix));
    assert_eq!(g.position, None);
    // With a fix the same fields are an error.
    assert_eq!(
        parse_body(&body("GPGGA", &GGA_FIELDS, &[(1, "garbage"), (2, "?")])),
        Err(ParseError::InvalidNumber(Field::Latitude))
    );
}

#[test]
fn a_course_of_360_degrees_is_normalised_to_zero() {
    let r = rmc(&body("GPRMC", &RMC_FIELDS, &[(7, "360.0")]));
    assert_angle_deg(rmc_data(&r).course_over_ground, 0.0, "RMC course");
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(0, "360"), (2, "360.00")]));
    let data = vtg_data(&v);
    assert_angle_deg(data.course_true, 0.0, "VTG true course");
    assert_angle_deg(data.course_magnetic, 0.0, "VTG magnetic course");
    assert_eq!(
        parse_body(&body("GPVTG", &VTG_FIELDS, &[(0, "360.1")])),
        Err(ParseError::OutOfRange(Field::Course))
    );
}

#[test]
fn magnetic_variation_is_zero_to_180_with_a_hemisphere() {
    let with = |value: &str, hemisphere: &str| {
        parse_body(&body("GPRMC", &RMC_FIELDS, &[(9, value), (10, hemisphere)]))
    };
    assert!(with("180.0", "W").is_ok());
    for (value, hemisphere, expected) in [
        (
            "180.1",
            "E",
            ParseError::OutOfRange(Field::MagneticVariation),
        ),
        (
            "-3.1",
            "W",
            ParseError::OutOfRange(Field::MagneticVariation),
        ),
        (
            "3.1",
            "",
            ParseError::InvalidHemisphere(Field::MagneticVariation),
        ),
        (
            "3.1",
            "N",
            ParseError::InvalidHemisphere(Field::MagneticVariation),
        ),
        (
            "3.1e0",
            "E",
            ParseError::InvalidNumber(Field::MagneticVariation),
        ),
    ] {
        assert_eq!(
            with(value, hemisphere),
            Err(expected),
            "{value} {hemisphere}"
        );
    }
    // An empty value is absent whatever the letter says.
    assert_eq!(
        rmc_data(&rmc(&body("GPRMC", &RMC_FIELDS, &[(9, ""), (10, "")]))).magnetic_variation,
        None
    );
}

#[test]
fn time_is_plain_digits() {
    // An exponent or a stray character in the fraction is rejected like one in any other number.
    for field in [
        "123519.5e1",
        "123519.0e-1",
        "123519.",
        "123519.+5",
        "123519. 5",
        "123519.5.5",
        "12 519",
        "+23519",
    ] {
        let b = body("GPRMC", &RMC_FIELDS, &[(0, field)]);
        assert_eq!(parse_body(&b), Err(ParseError::InvalidTime), "{field:?}");
    }
}

#[test]
fn addresses_are_upper_case_letters_and_digits() {
    for address in [
        "gprmc", "GPrmc", "gpRMC", "GP-MC", "GP MC", "G*RMC", "GP.MC",
    ] {
        let b = body(address, &RMC_FIELDS, &[]);
        assert_eq!(
            parse_body(&b),
            Err(ParseError::InvalidAddress),
            "{address:?}"
        );
    }
}

#[test]
fn proprietary_addresses_need_a_manufacturer_code() {
    for address in ["P", "PG", "PGR"] {
        assert_eq!(
            parse_body(&format!("{address},1")),
            Err(ParseError::InvalidAddress),
            "{address:?}"
        );
    }
    assert_eq!(
        parse_body("PGRM,1"),
        Ok(Sentence::Unsupported(Unsupported {
            talker: "P".to_string(),
            sentence_type: "GRM".to_string(),
        }))
    );
}

#[test]
fn unit_letters_are_checked_when_the_value_is_present() {
    // VTG: T, M, N and K.
    for (index, letter, field) in [
        (1, "M", Field::Course),
        (3, "T", Field::MagneticCourse),
        (5, "K", Field::Speed),
        (7, "N", Field::Speed),
        (1, "", Field::Course),
        (7, "", Field::Speed),
    ] {
        assert_eq!(
            parse_body(&body("GPVTG", &VTG_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(field)),
            "VTG field {index} = {letter:?}"
        );
    }
    // HDT: T.
    for letter in ["M", ""] {
        assert_eq!(
            parse_body(&format!("HEHDT,274.07,{letter}")),
            Err(ParseError::InvalidUnit(Field::Heading)),
            "HDT {letter:?}"
        );
    }
    // DBT: f, M and F.
    for (index, letter) in [(1, "M"), (3, "f"), (5, "M"), (1, ""), (3, "")] {
        assert_eq!(
            parse_body(&body("SDDBT", &DBT_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(Field::Depth)),
            "DBT field {index} = {letter:?}"
        );
    }
    // With the value empty, a missing letter is fine, and a wrong one is still wrong.
    assert_eq!(dbt("SDDBT,,,,,,").depth, None);
    assert_eq!(hdt("HEHDT,,").heading, None);
    assert_eq!(
        parse_body("SDDBT,,x,,,,"),
        Err(ParseError::InvalidUnit(Field::Depth))
    );
    // A void VTG is not read, so its letters do not matter.
    assert_eq!(
        vtg(&body("GPVTG", &VTG_FIELDS, &[(1, "X"), (8, "N")])).status,
        Validity::Void
    );
}

// --- Boundaries the mutation run showed were not pinned (criteria 3, 14 and 19) ---------------

#[test]
fn days_in_each_month_and_leap_years() {
    let date = |text: &str| parse_body(&body("GPRMC", &RMC_FIELDS, &[(8, text)])).map(|_| ());
    // Last valid day of every month in a non-leap year (2023), and one past it.
    for (month, last) in [
        (1, 31),
        (2, 28),
        (3, 31),
        (4, 30),
        (5, 31),
        (6, 30),
        (7, 31),
        (8, 31),
        (9, 30),
        (10, 31),
        (11, 30),
        (12, 31),
    ] {
        assert_eq!(
            date(&format!("{last:02}{month:02}23")),
            Ok(()),
            "{last}/{month}"
        );
        assert_eq!(
            date(&format!("{:02}{month:02}23", last + 1)),
            Err(ParseError::InvalidDate),
            "{}/{month}",
            last + 1
        );
    }
    // 29 February: a leap year (2024, 2000 and 1996) and a common one (2023, 2001).
    for year in ["24", "00", "96"] {
        assert_eq!(date(&format!("2902{year}")), Ok(()), "29 Feb {year}");
    }
    for year in ["23", "01", "97"] {
        assert_eq!(
            date(&format!("2902{year}")),
            Err(ParseError::InvalidDate),
            "29 Feb {year}"
        );
    }
    assert_eq!(date("300224"), Err(ParseError::InvalidDate));
    assert_eq!(date("010023"), Err(ParseError::InvalidDate));
    assert_eq!(date("011323"), Err(ParseError::InvalidDate));
    assert_eq!(date("000123"), Err(ParseError::InvalidDate));
}

#[test]
fn time_accepts_its_last_valid_value() {
    let time = |text: &str| parse_body(&body("GPRMC", &RMC_FIELDS, &[(0, text)])).map(|_| ());
    for ok in ["000000", "235959", "235959.999", "120000.0"] {
        assert_eq!(time(ok), Ok(()), "{ok}");
    }
    for bad in ["240000", "236000", "235960", "235960.0"] {
        assert_eq!(time(bad), Err(ParseError::InvalidTime), "{bad}");
    }
}

#[test]
fn a_negative_zero_is_read_as_zero() {
    // `-0` is a legal way to write zero, and it must not leave a sign bit behind.
    let g = gga(&body("GPGGA", &GGA_FIELDS, &[(7, "-0"), (8, "-0.0")]));
    for (value, what) in [(g.hdop, "HDOP"), (g.altitude, "altitude")] {
        let value = value.unwrap_or(f64::NAN);
        assert_eq!(value, 0.0, "{what}");
        assert!(value.is_sign_positive(), "{what} kept a negative sign");
    }
    let d = dpt("SDDPT,10.0,-0.0");
    assert!(d.offset.unwrap_or(f64::NAN).is_sign_positive());
}

#[test]
fn coordinate_digits_must_be_digits() {
    // Right length, wrong characters: the length check alone would let these through.
    for (latitude, longitude) in [("48x7.038", "01131.000"), ("4807.038", "0113a.000")] {
        let b = body("GPGGA", &GGA_FIELDS, &[(1, latitude), (3, longitude)]);
        assert!(
            matches!(parse_body(&b), Err(ParseError::InvalidNumber(_))),
            "{latitude} {longitude}"
        );
    }
}

// =================================================================================================
// SPEC-0007: group 1 (GLL, GNS, ZDA, HDG, HDM, THS)
// =================================================================================================
//
// Written before the decoders: they fail against the stubs in `parse.rs` by design. Every rejection
// test names the exact error, and a valid sentence is checked first wherever a test would otherwise
// pass for a decoder that rejects everything.

const TIME_123519: UtcTime = UtcTime {
    hour: 12,
    minute: 35,
    second: 19.0,
};

fn void_gll(body: &str) -> Gll {
    let g = gll(body);
    assert_eq!(g.status, Validity::Void, "{body} should be void");
    g
}

fn void_gns(body: &str) -> Gns {
    let g = gns(body);
    assert_eq!(g.status, Validity::Void, "{body} should be void");
    g
}

fn void_ths(body: &str) -> Ths {
    let t = ths(body);
    assert_eq!(t.status, Validity::Void, "{body} should be void");
    t
}

// --- GLL: criteria 1 to 4 ---------------------------------------------------------------------

#[test]
fn gll_example() {
    let g = gll(GLL);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!(g.time, Some(TIME_123519));
    let data = gll_data(&g);
    assert_position(data.position, 48.1173, 11.516_666_666_666_7);
    assert_eq!(data.mode, Some(PositionMode::Autonomous));
}

#[test]
fn gll_void_when_status_or_mode_says_so() {
    assert!(parse_body(GLL).is_ok(), "guard: a good sentence decodes");
    // Only status `A` is valid: an empty, lower-case, doubled or unknown status is not used.
    for status in ["V", "", "X", "a", "AA", "1"] {
        void_gll(&body("GPGLL", &GLL_FIELDS, &[(5, status)]));
    }
    // A mode of `N`, or a letter that is not a mode, voids a sentence whose status says `A`.
    for mode in ["N", "X", "a", "AA", "1", "V", "C", "U"] {
        void_gll(&body("GPGLL", &GLL_FIELDS, &[(6, mode)]));
    }
    // Void carries no position and no mode, whatever the other fields hold, and is not an error.
    let garbage = body(
        "GPGLL",
        &GLL_FIELDS,
        &[(0, "zz"), (1, "Q"), (2, "-"), (3, "9"), (6, "N")],
    );
    let g = void_gll(&garbage);
    assert_eq!(g.time, Some(TIME_123519));
}

#[test]
fn gll_void_keeps_the_time() {
    let g = void_gll(&body("GPGLL", &GLL_FIELDS, &[(5, "V")]));
    assert_eq!(g.time, Some(TIME_123519));
    let g = void_gll(&body("GPGLL", &GLL_FIELDS, &[(4, ""), (5, "V")]));
    assert_eq!(g.time, None);
    // The time is read even when the sentence is void, so a malformed one is still an error.
    assert_eq!(
        parse_body(&body("GPGLL", &GLL_FIELDS, &[(4, "256000"), (5, "V")])),
        Err(ParseError::InvalidTime)
    );
}

#[test]
fn gll_modes_are_kept() {
    for (letter, expected) in [
        ("A", PositionMode::Autonomous),
        ("D", PositionMode::Differential),
        ("E", PositionMode::Estimated),
        ("F", PositionMode::RtkFloat),
        ("M", PositionMode::Manual),
        ("P", PositionMode::Precise),
        ("R", PositionMode::RtkInteger),
        ("S", PositionMode::Simulator),
    ] {
        let g = gll(&body("GPGLL", &GLL_FIELDS, &[(6, letter)]));
        assert_eq!(gll_data(&g).mode, Some(expected), "mode {letter}");
        assert!(gll_data(&g).position.is_some(), "mode {letter}");
    }
}

#[test]
fn gll_without_a_mode_is_valid() {
    // Six fields, as NMEA versions before 2.3 sent.
    let six = GLL.rsplit_once(',').expect("a comma").0;
    let g = gll(six);
    assert_eq!(gll_data(&g).mode, None);
    assert_position(gll_data(&g).position, 48.1173, 11.516_666_666_666_7);
    // An empty mode field.
    let g = gll(&body("GPGLL", &GLL_FIELDS, &[(6, "")]));
    assert_eq!(gll_data(&g).mode, None);
    assert!(gll_data(&g).position.is_some());
}

#[test]
fn gll_field_count() {
    assert!(parse_body(GLL).is_ok(), "guard: a good sentence decodes");
    assert!(
        parse_body("GPGLL,4807.038,N,01131.000,E,123519,A").is_ok(),
        "guard: six fields are accepted"
    );
    assert_eq!(
        parse_body("GPGLL,4807.038,N,01131.000,E,123519"),
        Err(ParseError::FieldCount { found: 5 })
    );
    assert_eq!(
        parse_body("GPGLL,4807.038,N,01131.000,E"),
        Err(ParseError::FieldCount { found: 4 })
    );
    assert_eq!(
        parse_body(&format!("{GLL},")),
        Err(ParseError::FieldCount { found: 8 })
    );
}

#[test]
fn gll_empty_fields_are_absent() {
    let time_gone = gll(&body("GPGLL", &GLL_FIELDS, &[(4, "")]));
    assert_eq!(time_gone.time, None);
    assert!(gll_data(&time_gone).position.is_some());
    // A coordinate is absent when its value is empty, with or without its hemisphere letter.
    for (edits, name) in [
        (vec![(0, "")], "latitude"),
        (vec![(0, ""), (1, "")], "latitude and its letter"),
        (vec![(2, "")], "longitude"),
        (vec![(2, ""), (3, "")], "longitude and its letter"),
    ] {
        let g = gll(&body("GPGLL", &GLL_FIELDS, &edits));
        assert_eq!(gll_data(&g).position, None, "{name} empty");
    }
    // A filled field keeps the shared rules of SPEC-0005 criterion 3.
    assert_eq!(
        parse_body(&body("GPGLL", &GLL_FIELDS, &[(1, "")])),
        Err(ParseError::InvalidHemisphere(Field::Latitude)),
        "a latitude with no hemisphere letter is rejected, not absent"
    );
    assert_eq!(
        parse_body(&body("GPGLL", &GLL_FIELDS, &[(3, "X")])),
        Err(ParseError::InvalidHemisphere(Field::Longitude))
    );
    assert_eq!(
        parse_body(&body("GPGLL", &GLL_FIELDS, &[(0, "9100.000")])),
        Err(ParseError::OutOfRange(Field::Latitude))
    );
}

// --- GNS: criteria 5 to 8 ---------------------------------------------------------------------

#[test]
fn gns_example() {
    let g = gns(GNS);
    assert_eq!(g.talker.as_str(), "GN");
    assert_eq!(g.time, Some(TIME_123519));
    let data = gns_data(&g);
    assert_position(data.position, 48.1173, 11.516_666_666_666_7);
    assert_eq!(
        data.modes,
        vec![PositionMode::Autonomous, PositionMode::Differential]
    );
    assert_eq!(data.satellites, Some(12));
    assert_close(data.hdop.expect("hdop"), 0.9, 1e-12, "hdop");
    assert_close(data.altitude.expect("altitude"), 545.4, 1e-12, "altitude");
    assert_close(
        data.geoid_separation.expect("separation"),
        46.9,
        1e-12,
        "geoid separation",
    );
    assert_eq!(data.differential_age, None);
    assert_eq!(data.differential_station, None);
    assert_eq!(data.navigation_status, None);
}

#[test]
fn gns_mode_letters_per_constellation() {
    for (letter, expected) in [
        ("A", PositionMode::Autonomous),
        ("D", PositionMode::Differential),
        ("E", PositionMode::Estimated),
        ("F", PositionMode::RtkFloat),
        ("M", PositionMode::Manual),
        ("P", PositionMode::Precise),
        ("R", PositionMode::RtkInteger),
        ("S", PositionMode::Simulator),
    ] {
        let g = gns(&body("GNGNS", &GNS_FIELDS, &[(5, letter)]));
        assert_eq!(gns_data(&g).modes, vec![expected], "mode {letter}");
    }
    // One letter per constellation, in the order sent, with `N` and unknown letters kept.
    let g = gns(&body("GNGNS", &GNS_FIELDS, &[(5, "NAXD")]));
    assert_eq!(
        gns_data(&g).modes,
        vec![
            PositionMode::NotValid,
            PositionMode::Autonomous,
            PositionMode::Other('X'),
            PositionMode::Differential
        ]
    );
    // One valid constellation is enough, and the position is read.
    let g = gns(&body("GNGNS", &GNS_FIELDS, &[(5, "NR")]));
    assert!(gns_data(&g).position.is_some());
}

#[test]
fn gns_void_when_no_constellation_is_valid() {
    assert!(parse_body(GNS).is_ok(), "guard: a good sentence decodes");
    for mode in ["", "N", "NN", "X", "NX", "XYZ", "NNNNNNNN"] {
        let g = void_gns(&body("GNGNS", &GNS_FIELDS, &[(5, mode)]));
        assert_eq!(g.time, Some(TIME_123519), "mode {mode:?}");
    }
    // Void carries nothing and does not read the other fields.
    let garbage = body(
        "GNGNS",
        &GNS_FIELDS,
        &[
            (1, "zz"),
            (2, "Q"),
            (6, "999"),
            (7, "-1"),
            (8, "x"),
            (5, "N"),
        ],
    );
    void_gns(&garbage);
    // The time is read first, so a malformed one is still an error.
    assert_eq!(
        parse_body(&body("GNGNS", &GNS_FIELDS, &[(0, "999999"), (5, "N")])),
        Err(ParseError::InvalidTime)
    );
}

#[test]
fn gns_mode_length_and_characters() {
    let eight = gns(&body("GNGNS", &GNS_FIELDS, &[(5, "AAAAAAAA")]));
    assert_eq!(
        gns_data(&eight).modes.len(),
        8,
        "eight letters are accepted"
    );
    // A receiver with more constellations sends more letters; the position is not thrown away.
    for length in [9, 16] {
        let mode = "A".repeat(length);
        let long = gns(&body("GNGNS", &GNS_FIELDS, &[(5, &mode)]));
        assert_eq!(gns_data(&long).modes.len(), length);
    }
    for mode in ["a", "A1", "A ", "A-", "AAAAAAAAa"] {
        assert_eq!(
            parse_body(&body("GNGNS", &GNS_FIELDS, &[(5, mode)])),
            Err(ParseError::InvalidIndicator(Field::Mode)),
            "mode {mode:?}"
        );
    }
}

#[test]
fn gns_numeric_fields() {
    let with =
        |index: usize, value: &str| parse_body(&body("GNGNS", &GNS_FIELDS, &[(index, value)]));
    // Satellites: a whole number up to 255, as for GGA.
    let g = gns(&body("GNGNS", &GNS_FIELDS, &[(6, "255")]));
    assert_eq!(gns_data(&g).satellites, Some(255));
    assert_eq!(
        with(6, "256"),
        Err(ParseError::OutOfRange(Field::Satellites))
    );
    assert_eq!(
        with(6, "-1"),
        Err(ParseError::InvalidNumber(Field::Satellites))
    );
    assert_eq!(
        with(6, "1.5"),
        Err(ParseError::InvalidNumber(Field::Satellites))
    );
    // HDOP is not negative.
    assert_eq!(with(7, "-0.1"), Err(ParseError::OutOfRange(Field::Hdop)));
    assert_eq!(with(7, "1e0"), Err(ParseError::InvalidNumber(Field::Hdop)));
    // Altitude and geoid separation are signed, in metres, with no unit letters.
    let g = gns(&body("GNGNS", &GNS_FIELDS, &[(8, "-12.5"), (9, "-46.9")]));
    assert_close(
        gns_data(&g).altitude.expect("altitude"),
        -12.5,
        1e-12,
        "altitude",
    );
    assert_close(
        gns_data(&g).geoid_separation.expect("separation"),
        -46.9,
        1e-12,
        "separation",
    );
    assert_eq!(
        with(8, "1e3"),
        Err(ParseError::InvalidNumber(Field::Altitude))
    );
    assert_eq!(
        with(9, "x"),
        Err(ParseError::InvalidNumber(Field::GeoidSeparation))
    );
    // Position follows the shared rules.
    assert_eq!(
        with(2, "X"),
        Err(ParseError::InvalidHemisphere(Field::Latitude))
    );
}

#[test]
fn gns_navigation_status() {
    for (letter, expected) in [
        ("S", NavigationStatus::Safe),
        ("C", NavigationStatus::Caution),
        ("U", NavigationStatus::Unsafe),
        ("V", NavigationStatus::NotValid),
    ] {
        let mut fields = GNS_FIELDS.to_vec();
        fields.push(letter);
        let g = gns(&format!("GNGNS,{}", fields.join(",")));
        // The status is kept and never voids the sentence.
        assert_eq!(gns_data(&g).navigation_status, Some(expected), "{letter}");
        assert!(gns_data(&g).position.is_some(), "{letter}");
    }
    // Missing and empty are both absent.
    assert_eq!(gns_data(&gns(GNS)).navigation_status, None);
    let g = gns(&format!("GNGNS,{},", GNS_FIELDS.join(",")));
    assert_eq!(gns_data(&g).navigation_status, None);
    for letter in ["X", "s", "SS", "1", "N"] {
        assert_eq!(
            parse_body(&format!("GNGNS,{},{letter}", GNS_FIELDS.join(","))),
            Err(ParseError::InvalidIndicator(Field::NavigationStatus)),
            "status {letter:?}"
        );
    }
}

#[test]
fn gns_field_count() {
    assert!(parse_body(GNS).is_ok(), "guard: a good sentence decodes");
    assert_eq!(
        parse_body("GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,"),
        Err(ParseError::FieldCount { found: 11 })
    );
    assert_eq!(
        parse_body("GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9"),
        Err(ParseError::FieldCount { found: 10 })
    );
    assert_eq!(
        parse_body(&format!("GNGNS,{},,", GNS_FIELDS.join(","))),
        Err(ParseError::FieldCount { found: 14 })
    );
}

#[test]
fn gns_differential_age_and_station() {
    assert!(parse_body(GNS).is_ok(), "guard: a good sentence decodes");
    let with = |age: &str, station: &str| {
        parse_body(&body("GNGNS", &GNS_FIELDS, &[(10, age), (11, station)]))
    };
    let data = |age: &str, station: &str| match with(age, station) {
        Ok(Sentence::Gns(g)) => gns_data(&g).clone(),
        other => panic!("expected a GNS for {age:?} {station:?}, got {other:?}"),
    };
    // Seconds, and a station ID written with leading zeros.
    let d = data("2.0", "0123");
    assert_close(d.differential_age.expect("age"), 2.0, 1e-12, "age");
    assert_eq!(d.differential_station, Some(123));
    assert_eq!(data("0", "0").differential_age, Some(0.0));
    assert_eq!(data("12", "4095").differential_station, Some(4095));
    assert_eq!(data("1.5", "7").differential_station, Some(7));
    // Empty is absent, never zero.
    let d = data("", "");
    assert_eq!((d.differential_age, d.differential_station), (None, None));
    // The age is not negative and a plain decimal; the station is up to four digits, at most 4095.
    assert_eq!(
        with("-1", ""),
        Err(ParseError::OutOfRange(Field::DifferentialAge))
    );
    assert_eq!(
        with("x", ""),
        Err(ParseError::InvalidNumber(Field::DifferentialAge))
    );
    assert_eq!(
        with("1e1", ""),
        Err(ParseError::InvalidNumber(Field::DifferentialAge))
    );
    assert_eq!(
        with("", "4096"),
        Err(ParseError::OutOfRange(Field::DifferentialStation))
    );
    for station in ["12a", "-1", "+1", "1.0", "12345", "00000", " 1"] {
        assert_eq!(
            with("", station),
            Err(ParseError::InvalidNumber(Field::DifferentialStation)),
            "station {station:?}"
        );
    }
}

#[test]
fn gns_void_does_not_read_age_or_station() {
    for mode in ["N", ""] {
        let b = body(
            "GNGNS",
            &GNS_FIELDS,
            &[(5, mode), (10, "zz"), (11, "99999")],
        );
        void_gns(&b);
    }
}

// --- ZDA: criteria 9 to 11 --------------------------------------------------------------------

#[test]
fn zda_example() {
    let z = zda(ZDA);
    assert_eq!(z.talker.as_str(), "GP");
    assert_eq!(z.time, Some(TIME_123519));
    assert_eq!(
        z.date,
        Some(Date {
            year: 1994,
            month: 3,
            day: 23
        })
    );
    assert_eq!(z.local_zone_minutes, Some(0));
}

fn zda_date(day: &str, month: &str, year: &str) -> Result<Option<Date>, ParseError> {
    match parse_body(&body(
        "GPZDA",
        &ZDA_FIELDS,
        &[(1, day), (2, month), (3, year)],
    ))? {
        Sentence::Zda(z) => Ok(z.date),
        other => panic!("expected a ZDA, got {other:?}"),
    }
}

#[test]
fn zda_date_rules() {
    let date = |year, month, day| Ok(Some(Date { year, month, day }));
    assert_eq!(zda_date("29", "02", "2000"), date(2000, 2, 29), "leap year");
    assert_eq!(zda_date("29", "02", "2024"), date(2024, 2, 29), "leap year");
    assert_eq!(
        zda_date("31", "12", "9999"),
        date(9999, 12, 31),
        "last year"
    );
    assert_eq!(zda_date("01", "01", "1980"), date(1980, 1, 1), "first year");
    for (day, month, year) in [
        ("29", "02", "2100"), // not a leap year
        ("29", "02", "2023"),
        ("30", "02", "1994"),
        ("31", "04", "1994"),
        ("00", "03", "1994"),
        ("32", "03", "1994"),
        ("23", "00", "1994"),
        ("23", "13", "1994"),
        ("23", "03", "1979"), // before the GPS epoch
        ("23", "03", "0000"),
        ("23", "03", "94"), // two digits
        ("23", "03", "19944"),
        ("3", "03", "1994"), // one digit
        ("023", "03", "1994"),
        ("23", "3", "1994"),
        ("2a", "03", "1994"),
        ("+3", "03", "1994"),
        ("23", "03", "199x"),
        ("23", "03", "-994"),
    ] {
        assert_eq!(
            zda_date(day, month, year),
            Err(ParseError::InvalidDate),
            "{day}/{month}/{year}"
        );
    }
}

#[test]
fn zda_partial_date_rejected() {
    assert_eq!(zda_date("", "", ""), Ok(None), "all three empty is absent");
    assert!(zda_date("23", "03", "1994").is_ok(), "guard");
    for (day, month, year) in [
        ("", "03", "1994"),
        ("23", "", "1994"),
        ("23", "03", ""),
        ("", "", "1994"),
        ("", "03", ""),
        ("23", "", ""),
    ] {
        assert_eq!(
            zda_date(day, month, year),
            Err(ParseError::InvalidDate),
            "{day:?}/{month:?}/{year:?}"
        );
    }
    // The time is independent of the date.
    let z = zda(&body("GPZDA", &ZDA_FIELDS, &[(0, "")]));
    assert_eq!(z.time, None);
    assert!(z.date.is_some());
    assert_eq!(
        parse_body(&body("GPZDA", &ZDA_FIELDS, &[(0, "246000")])),
        Err(ParseError::InvalidTime)
    );
}

fn zda_zone(hours: &str, minutes: &str) -> Result<Option<i16>, ParseError> {
    match parse_body(&body("GPZDA", &ZDA_FIELDS, &[(4, hours), (5, minutes)]))? {
        Sentence::Zda(z) => Ok(z.local_zone_minutes),
        other => panic!("expected a ZDA, got {other:?}"),
    }
}

#[test]
fn zda_local_zone() {
    for (hours, minutes, expected) in [
        ("00", "00", Some(0)),
        ("05", "30", Some(330)),
        ("-05", "30", Some(-330)),
        ("-00", "30", Some(-30)),
        ("13", "00", Some(780)),
        ("-13", "00", Some(-780)),
        ("13", "01", Some(781)),
        ("-13", "59", Some(-839)),
        ("", "", None),
    ] {
        assert_eq!(
            zda_zone(hours, minutes),
            Ok(expected),
            "{hours:?} {minutes:?}"
        );
    }
}

#[test]
fn zda_local_zone_rejects() {
    assert!(zda_zone("00", "00").is_ok(), "guard");
    for (hours, minutes) in [
        ("14", "00"),
        ("-14", "00"),
        ("00", "60"),
        ("05", ""), // half a zone
        ("", "30"),
        ("5", "00"), // one digit
        ("005", "00"),
        ("++05", "00"),
        ("+-05", "00"),
        ("05", "-30"), // the sign belongs to the hours
        ("05", "+30"),
        ("05", "3"),
        ("0x", "00"),
        ("--5", "00"),
        ("-", "00"),
        ("05", "3x"),
    ] {
        assert_eq!(
            zda_zone(hours, minutes),
            Err(ParseError::InvalidLocalZone),
            "{hours:?} {minutes:?}"
        );
    }
}

// --- HDG, HDM, THS: criteria 12 to 16 ---------------------------------------------------------

#[test]
fn hdg_example() {
    let h = hdg(HDG);
    assert_eq!(h.talker.as_str(), "HC");
    assert_angle_deg(h.heading, 98.3, "heading");
    assert_angle_deg(h.deviation, 1.2, "deviation, east is positive");
    assert_angle_deg(h.variation, -12.6, "variation, west is negative");
}

#[test]
fn hdg_fields_are_independent() {
    assert!(parse_body(HDG).is_ok(), "guard: a good sentence decodes");
    let h = hdg(&body("HCHDG", &HDG_FIELDS, &[(0, "")]));
    assert_eq!(h.heading, None);
    assert!(h.deviation.is_some() && h.variation.is_some());
    // An empty value is absent whatever its letter says, with or without a letter.
    for letter in ["", "E", "W", "X"] {
        let h = hdg(&body("HCHDG", &HDG_FIELDS, &[(1, ""), (2, letter)]));
        assert_eq!(h.deviation, None, "letter {letter:?}");
        assert!(
            h.heading.is_some() && h.variation.is_some(),
            "letter {letter:?}"
        );
        let h = hdg(&body("HCHDG", &HDG_FIELDS, &[(3, ""), (4, letter)]));
        assert_eq!(h.variation, None, "letter {letter:?}");
        assert!(
            h.heading.is_some() && h.deviation.is_some(),
            "letter {letter:?}"
        );
    }
    // East and west.
    let h = hdg(&body("HCHDG", &HDG_FIELDS, &[(2, "W"), (4, "E")]));
    assert_angle_deg(h.deviation, -1.2, "deviation west");
    assert_angle_deg(h.variation, 12.6, "variation east");
}

#[test]
fn hdg_ranges_and_hemispheres() {
    let with = |edits: &[(usize, &str)]| parse_body(&body("HCHDG", &HDG_FIELDS, edits));
    // Heading: 0 to 360, and 360 is north.
    assert_eq!(
        hdg(&body("HCHDG", &HDG_FIELDS, &[(0, "360.0")]))
            .heading
            .map(Angle::radians),
        Some(0.0)
    );
    assert_eq!(
        hdg(&body("HCHDG", &HDG_FIELDS, &[(0, "0.0")]))
            .heading
            .map(Angle::radians),
        Some(0.0)
    );
    assert_eq!(
        with(&[(0, "360.1")]),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(
        with(&[(0, "-0.1")]),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(
        with(&[(0, "1e2")]),
        Err(ParseError::InvalidNumber(Field::Heading))
    );
    // Deviation and variation: 0 to 180 with a letter.
    let h = hdg(&body(
        "HCHDG",
        &HDG_FIELDS,
        &[(1, "180.0"), (2, "W"), (3, "180.0"), (4, "E")],
    ));
    assert_angle_deg(h.deviation, -180.0, "deviation");
    assert_angle_deg(h.variation, 180.0, "variation");
    for (value, letter, deviation, expected) in [
        (
            "180.1",
            "E",
            true,
            ParseError::OutOfRange(Field::MagneticDeviation),
        ),
        (
            "-1.0",
            "E",
            true,
            ParseError::OutOfRange(Field::MagneticDeviation),
        ),
        (
            "1.0",
            "",
            true,
            ParseError::InvalidHemisphere(Field::MagneticDeviation),
        ),
        (
            "1.0",
            "N",
            true,
            ParseError::InvalidHemisphere(Field::MagneticDeviation),
        ),
        (
            "1.0",
            "e",
            true,
            ParseError::InvalidHemisphere(Field::MagneticDeviation),
        ),
        (
            "1e0",
            "E",
            true,
            ParseError::InvalidNumber(Field::MagneticDeviation),
        ),
        (
            "180.1",
            "W",
            false,
            ParseError::OutOfRange(Field::MagneticVariation),
        ),
        (
            "-1.0",
            "W",
            false,
            ParseError::OutOfRange(Field::MagneticVariation),
        ),
        (
            "1.0",
            "",
            false,
            ParseError::InvalidHemisphere(Field::MagneticVariation),
        ),
        (
            "1.0",
            "S",
            false,
            ParseError::InvalidHemisphere(Field::MagneticVariation),
        ),
        (
            "1e0",
            "W",
            false,
            ParseError::InvalidNumber(Field::MagneticVariation),
        ),
    ] {
        let result = if deviation {
            with(&[(1, value), (2, letter)])
        } else {
            with(&[(3, value), (4, letter)])
        };
        assert_eq!(result, Err(expected), "{value} {letter}");
    }
}

#[test]
fn hdg_field_count() {
    assert!(parse_body(HDG).is_ok(), "guard: a good sentence decodes");
    assert_eq!(
        parse_body("HCHDG,98.3,1.2,E,12.6"),
        Err(ParseError::FieldCount { found: 4 })
    );
    assert_eq!(
        parse_body(&format!("{HDG},")),
        Err(ParseError::FieldCount { found: 6 })
    );
}

#[test]
fn hdm_example_and_unit() {
    let h = hdm(HDM);
    assert_eq!(h.talker.as_str(), "HC");
    assert_angle_deg(h.heading, 98.3, "heading");
    // The letter must be `M` when the heading is present, and a missing one is an error then.
    for letter in ["", "T", "m", "MM", "N"] {
        assert_eq!(
            parse_body(&body("HCHDM", &HDM_FIELDS, &[(1, letter)])),
            Err(ParseError::InvalidUnit(Field::Heading)),
            "letter {letter:?}"
        );
    }
    // With no heading, the letter is not needed and an empty heading is absent.
    for letter in ["", "M"] {
        let h = hdm(&body("HCHDM", &HDM_FIELDS, &[(0, ""), (1, letter)]));
        assert_eq!(h.heading, None, "letter {letter:?}");
    }
    assert_eq!(
        parse_body("HCHDM,98.3"),
        Err(ParseError::FieldCount { found: 1 })
    );
}

#[test]
fn hdm_360_is_zero() {
    assert_eq!(hdm("HCHDM,360.0,M").heading.map(Angle::radians), Some(0.0));
    assert_eq!(hdm("HCHDM,0.0,M").heading.map(Angle::radians), Some(0.0));
    let almost = hdm("HCHDM,359.99,M").heading.expect("heading").radians();
    assert!((0.0..TAU).contains(&almost));
    assert_close(almost, 359.99_f64.to_radians(), 1e-12, "359.99");
    assert_eq!(
        parse_body("HCHDM,360.1,M"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(
        parse_body("HCHDM,-1,M"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
}

#[test]
fn ths_example() {
    let t = ths(THS);
    assert_eq!(t.talker.as_str(), "GP");
    let data = ths_data(&t);
    assert_angle_deg(data.heading, 338.0, "heading");
    assert_eq!(data.mode, HeadingMode::Autonomous);
}

#[test]
fn ths_valid_modes_are_kept() {
    for (letter, expected) in [
        ("A", HeadingMode::Autonomous),
        ("E", HeadingMode::Estimated),
        ("M", HeadingMode::Manual),
        ("S", HeadingMode::Simulator),
    ] {
        let t = ths(&body("GPTHS", &THS_FIELDS, &[(1, letter)]));
        assert_eq!(ths_data(&t).mode, expected, "mode {letter}");
        assert_angle_deg(ths_data(&t).heading, 338.0, "heading");
    }
}

#[test]
fn ths_void_modes() {
    assert!(parse_body(THS).is_ok(), "guard: a good sentence decodes");
    for mode in ["V", "", "X", "a", "AA", "N", "1", "D"] {
        void_ths(&body("GPTHS", &THS_FIELDS, &[(1, mode)]));
        // The heading is not read, so a malformed one does not matter.
        void_ths(&body("GPTHS", &THS_FIELDS, &[(0, "zz"), (1, mode)]));
        void_ths(&body("GPTHS", &THS_FIELDS, &[(0, "999"), (1, mode)]));
    }
}

#[test]
fn ths_valid_with_no_heading() {
    let t = ths(&body("GPTHS", &THS_FIELDS, &[(0, "")]));
    assert_eq!(ths_data(&t).heading, None);
    assert_eq!(ths_data(&t).mode, HeadingMode::Autonomous);
    // 360 is north; anything outside 0 to 360 is rejected, not clamped.
    assert_eq!(
        ths_data(&ths("GPTHS,360.0,A")).heading.map(Angle::radians),
        Some(0.0)
    );
    assert_eq!(
        parse_body("GPTHS,360.1,A"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(
        parse_body("GPTHS,-1.0,A"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(
        parse_body("GPTHS,1e2,A"),
        Err(ParseError::InvalidNumber(Field::Heading))
    );
    assert_eq!(
        parse_body("GPTHS,338.0"),
        Err(ParseError::FieldCount { found: 1 })
    );
}

#[test]
fn a_west_value_of_zero_is_positive_zero() {
    // `-0.0` would compare equal to zero but print as "-0" and differ in its bit pattern; the
    // number decoder already turns a negative zero into zero, and so does this one (reviewer, #104).
    let h = hdg(&body(
        "HCHDG",
        &HDG_FIELDS,
        &[(1, "0.0"), (2, "W"), (3, "0.0"), (4, "W")],
    ));
    for (name, angle) in [("deviation", h.deviation), ("variation", h.variation)] {
        let radians = angle.expect(name).radians();
        assert!(
            radians == 0.0 && radians.is_sign_positive(),
            "{name}: {radians:?}"
        );
    }
    let b = body("GPRMC", &RMC_FIELDS, &[(9, "000.0"), (10, "W")]);
    let radians = rmc_data(&rmc(&b))
        .magnetic_variation
        .expect("variation")
        .radians();
    assert!(radians.is_sign_positive(), "RMC variation: {radians:?}");
}

#[test]
fn zda_utc_offset_follows_the_zone_sign() {
    // The zone is added to local time to obtain UTC: positive in the west, negative in the east.
    for (hours, minutes, expected) in [
        ("00", "00", Some(0)),
        ("08", "00", Some(-480)), // US Pacific standard time
        ("-05", "30", Some(330)), // India
        ("-00", "30", Some(30)),  // half an hour east
        ("00", "30", Some(-30)),  // half an hour west
        ("-13", "00", Some(780)),
        ("13", "59", Some(-839)),
        ("", "", None),
    ] {
        let z = zda(&body("GPZDA", &ZDA_FIELDS, &[(4, hours), (5, minutes)]));
        assert_eq!(z.utc_offset_minutes(), expected, "{hours:?} {minutes:?}");
    }
}

// --- SPEC-0008: RMC and VTG mode indicator and navigation status ------------------------------

const VALID_MODES: [(&str, PositionMode); 5] = [
    ("A", PositionMode::Autonomous),
    ("D", PositionMode::Differential),
    ("F", PositionMode::RtkFloat),
    ("P", PositionMode::Precise),
    ("R", PositionMode::RtkInteger),
];

/// Modes that make an RMC or VTG void: not valid, not a mode letter, or more than one letter.
const VOID_MODES: [&str; 9] = ["N", "E", "M", "S", "X", "a", "1", "AA", "AD"];

#[test]
fn rmc_valid_modes_are_kept() {
    let plain = rmc(RMC);
    for (letter, mode) in VALID_MODES {
        let r = rmc(&format!("{RMC},{letter}"));
        let data = rmc_data(&r);
        assert_eq!(data.mode, Some(mode), "mode {letter}");
        // Everything else is as in the sentence without a mode.
        assert_eq!(data.position, rmc_data(&plain).position, "mode {letter}");
        assert_eq!(
            data.speed_over_ground,
            rmc_data(&plain).speed_over_ground,
            "mode {letter}"
        );
        assert_eq!((r.time, r.date), (plain.time, plain.date), "mode {letter}");
    }
}

#[test]
fn rmc_void_when_mode_says_so() {
    for mode in VOID_MODES {
        let r = rmc(&format!("{RMC},{mode}"));
        assert_eq!(r.status, Validity::Void, "mode {mode:?}");
        assert!(r.time.is_some() && r.date.is_some(), "mode {mode:?}");
    }
    // Status `V` is void whatever the mode says (criterion 16 of SPEC-0005, unchanged).
    for (letter, _) in VALID_MODES {
        let b = body("GPRMC", &RMC_FIELDS, &[(1, "V")]);
        assert_eq!(rmc(&format!("{b},{letter}")).status, Validity::Void);
    }
}

#[test]
fn rmc_void_by_mode_reads_nothing_else() {
    // Garbage in every value field is not an error when the mode already says void.
    let b = body(
        "GPRMC",
        &RMC_FIELDS,
        &[
            (2, "abc"),
            (3, "X"),
            (6, "nan"),
            (7, "999"),
            (9, "zz"),
            (10, "?"),
        ],
    );
    for mode in ["N", "S"] {
        let r = rmc(&format!("{b},{mode},X"));
        assert_eq!(r.status, Validity::Void, "mode {mode}");
        assert_eq!(r.time, Some(TIME_123519));
    }
    // The same garbage with a good mode is still an error, so the guard above proves something.
    assert!(parse_body(&format!("{b},A")).is_err());
}

#[test]
fn rmc_without_a_mode_is_valid() {
    assert_eq!(rmc_data(&rmc(RMC)).mode, None);
    let r = rmc(&format!("{RMC},"));
    assert_eq!(rmc_data(&r).mode, None);
    // An empty mode next to a filled navigation status.
    let r = rmc(&format!("{RMC},,S"));
    assert_eq!(rmc_data(&r).mode, None);
    assert_eq!(rmc_data(&r).navigation_status, Some(NavigationStatus::Safe));
}

#[test]
fn rmc_navigation_status() {
    for (letter, expected) in [
        ("S", NavigationStatus::Safe),
        ("C", NavigationStatus::Caution),
        ("U", NavigationStatus::Unsafe),
        ("V", NavigationStatus::NotValid),
    ] {
        let r = rmc(&format!("{RMC},A,{letter}"));
        assert_eq!(rmc_data(&r).navigation_status, Some(expected), "{letter}");
        assert_eq!(rmc_data(&r).mode, Some(PositionMode::Autonomous));
    }
    assert_eq!(rmc_data(&rmc(&format!("{RMC},A,"))).navigation_status, None);
    for bad in ["X", "s", "SS", "1"] {
        assert_eq!(
            parse_body(&format!("{RMC},A,{bad}")),
            Err(ParseError::InvalidIndicator(Field::NavigationStatus)),
            "status {bad:?}"
        );
    }
    // A void sentence does not read it: by mode, and by status.
    assert_eq!(rmc(&format!("{RMC},N,X")).status, Validity::Void);
    let b = body("GPRMC", &RMC_FIELDS, &[(1, "V")]);
    assert_eq!(rmc(&format!("{b},A,X")).status, Validity::Void);
}

#[test]
fn vtg_valid_modes_are_kept() {
    for (letter, mode) in VALID_MODES {
        let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, letter)]));
        assert_eq!(vtg_data(&v).mode, Some(mode), "mode {letter}");
        assert_close(
            vtg_data(&v).speed_over_ground.expect("speed"),
            5.5 * KNOT,
            1e-9,
            "speed",
        );
    }
}

#[test]
fn vtg_void_when_mode_says_so() {
    for mode in VOID_MODES {
        let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, mode)]));
        assert_eq!(v.status, Validity::Void, "mode {mode:?}");
    }
    // Nothing else is read: a wrong unit letter is not an error in a void sentence ...
    let wrong_unit = body("GPVTG", &VTG_FIELDS, &[(1, "X"), (8, "S")]);
    assert_eq!(vtg(&wrong_unit).status, Validity::Void);
    // ... but it is with a good mode, so the case above proves something.
    assert!(parse_body(&body("GPVTG", &VTG_FIELDS, &[(1, "X")])).is_err());
}

#[test]
fn vtg_without_a_mode_is_valid() {
    let v = vtg(&body("GPVTG", &VTG_FIELDS, &[(8, "")]));
    assert_eq!(vtg_data(&v).mode, None);
    let eight = "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K";
    assert_eq!(vtg_data(&vtg(eight)).mode, None);
}

// --- SPEC-0009: MWV, MWD, VWR, MTW, VHW -------------------------------------------------------

fn mwv(body: &str) -> Mwv {
    match parse_body(body) {
        Ok(Sentence::Mwv(m)) => m,
        other => panic!("expected an MWV from {body}, got {other:?}"),
    }
}

fn mwv_data(m: &Mwv) -> &MwvData {
    match &m.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid MWV, got void"),
    }
}

fn mwd(body: &str) -> Mwd {
    match parse_body(body) {
        Ok(Sentence::Mwd(m)) => m,
        other => panic!("expected an MWD from {body}, got {other:?}"),
    }
}

fn vwr(body: &str) -> Vwr {
    match parse_body(body) {
        Ok(Sentence::Vwr(v)) => v,
        other => panic!("expected a VWR from {body}, got {other:?}"),
    }
}

fn mtw(body: &str) -> Mtw {
    match parse_body(body) {
        Ok(Sentence::Mtw(m)) => m,
        other => panic!("expected an MTW from {body}, got {other:?}"),
    }
}

fn vhw(body: &str) -> Vhw {
    match parse_body(body) {
        Ok(Sentence::Vhw(v)) => v,
        other => panic!("expected a VHW from {body}, got {other:?}"),
    }
}

fn mwv_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("WIMWV", &MWV_FIELDS, edits))
}

fn mwd_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("IIMWD", &MWD_FIELDS, edits))
}

fn vwr_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("IIVWR", &VWR_FIELDS, edits))
}

fn vhw_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("IIVHW", &VHW_FIELDS, edits))
}

/// One statute mile in metres, exactly.
const STATUTE_MILE: f64 = 1609.344;

// MWV: criteria 1 to 5

#[test]
fn mwv_example() {
    let m = mwv(MWV);
    assert_eq!(m.talker.as_str(), "WI");
    let data = mwv_data(&m);
    assert_angle_deg(data.angle, 45.0, "angle");
    assert_eq!(data.reference, Some(WindReference::Relative));
    assert_close(data.speed.expect("speed"), 12.5 * KNOT, 1e-9, "speed");
    assert_close(12.5 * KNOT, 6.4306, 1e-4, "the spec's figure");
}

#[test]
fn mwv_void_when_status_is_not_a() {
    assert!(matches!(mwv(MWV).status, Validity::Valid(_)), "guard");
    for status in ["V", "", "X", "a", "AA", "1"] {
        // Garbage in every other field is not an error when the status says void.
        let edits = [(0, "abc"), (1, "Z"), (2, "nan"), (3, "Q"), (4, status)];
        assert_eq!(
            mwv(&body("WIMWV", &MWV_FIELDS, &edits)).status,
            Validity::Void,
            "status {status:?}"
        );
        assert_eq!(
            mwv(&body("WIMWV", &MWV_FIELDS, &[(4, status)])).status,
            Validity::Void,
            "status {status:?}"
        );
    }
}

#[test]
fn mwv_reference() {
    for (letter, expected) in [
        ("R", Some(WindReference::Relative)),
        ("T", Some(WindReference::Theoretical)),
        ("", None),
    ] {
        let m = mwv(&body("WIMWV", &MWV_FIELDS, &[(1, letter)]));
        assert_eq!(mwv_data(&m).reference, expected, "reference {letter:?}");
    }
    for bad in ["X", "r", "RR", "1"] {
        assert_eq!(
            mwv_with(&[(1, bad)]),
            Err(ParseError::InvalidIndicator(Field::Reference)),
            "reference {bad:?}"
        );
    }
}

#[test]
fn mwv_speed_units() {
    for (unit, speed, expected) in [
        ("K", "36.0", 10.0),
        ("M", "7.5", 7.5),
        ("N", "10.0", 10.0 * KNOT),
        ("S", "10.0", 10.0 * STATUTE_MILE / 3600.0),
    ] {
        let m = mwv(&body("WIMWV", &MWV_FIELDS, &[(2, speed), (3, unit)]));
        assert_close(mwv_data(&m).speed.expect("speed"), expected, 1e-9, unit);
    }
    // A speed needs one of the four letters; so does a letter on its own when it is not one of them.
    for bad in ["", "X", "k", "KN", "1"] {
        assert_eq!(
            mwv_with(&[(3, bad)]),
            Err(ParseError::InvalidUnit(Field::WindSpeed)),
            "unit {bad:?}"
        );
    }
    assert_eq!(
        mwv_with(&[(2, ""), (3, "X")]),
        Err(ParseError::InvalidUnit(Field::WindSpeed))
    );
    // No speed and no unit, or a unit and no speed, is fine.
    for unit in ["", "N"] {
        let m = mwv(&body("WIMWV", &MWV_FIELDS, &[(2, ""), (3, unit)]));
        assert_eq!(mwv_data(&m).speed, None, "unit {unit:?}");
    }
}

#[test]
fn mwv_ranges_and_absent_fields() {
    let m = mwv(&body("WIMWV", &MWV_FIELDS, &[(0, "360.0")]));
    let angle = mwv_data(&m).angle.expect("angle");
    assert_eq!(angle.radians(), 0.0);
    assert!(angle.radians().is_sign_positive());
    assert_angle_deg(
        mwv_data(&mwv(&body("WIMWV", &MWV_FIELDS, &[(0, "359.9")]))).angle,
        359.9,
        "359.9",
    );
    assert_eq!(
        mwv_with(&[(0, "360.1")]),
        Err(ParseError::OutOfRange(Field::WindAngle))
    );
    assert_eq!(
        mwv_with(&[(0, "-1.0")]),
        Err(ParseError::OutOfRange(Field::WindAngle))
    );
    assert_eq!(
        mwv_with(&[(0, "abc")]),
        Err(ParseError::InvalidNumber(Field::WindAngle))
    );
    assert_eq!(
        mwv_with(&[(2, "-1.0")]),
        Err(ParseError::OutOfRange(Field::WindSpeed))
    );
    assert_eq!(
        mwv_with(&[(2, "x")]),
        Err(ParseError::InvalidNumber(Field::WindSpeed))
    );
    let m = mwv(&body("WIMWV", &MWV_FIELDS, &[(0, "")]));
    assert_eq!(mwv_data(&m).angle, None);
    assert!(mwv_data(&mwv(MWV)).speed.is_some());
}

// MWD: criteria 6 and 7

#[test]
fn mwd_example() {
    let m = mwd(MWD);
    assert_eq!(m.talker.as_str(), "II");
    assert_angle_deg(m.direction_true, 270.0, "true direction");
    assert_angle_deg(m.direction_magnetic, 262.5, "magnetic direction");
    assert_close(
        m.speed.expect("speed"),
        12.5 * KNOT,
        1e-9,
        "speed from knots",
    );
}

#[test]
fn mwd_values_are_independent() {
    let m = mwd(&body("IIMWD", &MWD_FIELDS, &[(0, "")]));
    assert_eq!(m.direction_true, None);
    assert_angle_deg(m.direction_magnetic, 262.5, "magnetic");
    assert!(m.speed.is_some());
    let m = mwd(&body("IIMWD", &MWD_FIELDS, &[(2, "")]));
    assert_angle_deg(m.direction_true, 270.0, "true");
    assert_eq!(m.direction_magnetic, None);
    // The speed in m/s alone, and the one in knots alone.
    let m = mwd(&body("IIMWD", &MWD_FIELDS, &[(4, "")]));
    assert_close(m.speed.expect("m/s"), 6.4, 1e-12, "m/s");
    let m = mwd(&body("IIMWD", &MWD_FIELDS, &[(6, "")]));
    assert_close(m.speed.expect("knots"), 12.5 * KNOT, 1e-9, "knots");
    let m = mwd(&body("IIMWD", &MWD_FIELDS, &[(4, ""), (6, "")]));
    assert_eq!(m.speed, None);
}

#[test]
fn mwd_units_and_ranges() {
    for (index, bad, field) in [
        (1, "M", Field::WindDirection),
        (1, "", Field::WindDirection),
        (3, "T", Field::MagneticWindDirection),
        (3, "", Field::MagneticWindDirection),
        (5, "K", Field::WindSpeed),
        (5, "", Field::WindSpeed),
        (7, "N", Field::WindSpeed),
        (7, "", Field::WindSpeed),
    ] {
        assert_eq!(
            mwd_with(&[(index, bad)]),
            Err(ParseError::InvalidUnit(field)),
            "field {index} letter {bad:?}"
        );
    }
    let m = mwd(&body("IIMWD", &MWD_FIELDS, &[(0, "360.0"), (2, "360.0")]));
    assert_eq!(m.direction_true.expect("true").radians(), 0.0);
    assert_eq!(m.direction_magnetic.expect("magnetic").radians(), 0.0);
    assert_eq!(
        mwd_with(&[(0, "360.1")]),
        Err(ParseError::OutOfRange(Field::WindDirection))
    );
    assert_eq!(
        mwd_with(&[(2, "-0.1")]),
        Err(ParseError::OutOfRange(Field::MagneticWindDirection))
    );
    assert_eq!(
        mwd_with(&[(0, "x")]),
        Err(ParseError::InvalidNumber(Field::WindDirection))
    );
    assert_eq!(
        mwd_with(&[(4, "-1.0")]),
        Err(ParseError::OutOfRange(Field::WindSpeed))
    );
    assert_eq!(
        mwd_with(&[(6, "-1.0")]),
        Err(ParseError::OutOfRange(Field::WindSpeed))
    );
    // Two speeds that disagree.
    assert_eq!(mwd_with(&[(6, "3.0")]), Err(ParseError::InconsistentSpeed));
}

// VWR: criteria 8 and 9

#[test]
fn vwr_example_and_signed_angle() {
    let v = vwr(VWR);
    assert_eq!(v.talker.as_str(), "II");
    assert_angle_deg(v.angle, 75.0, "starboard");
    assert_close(v.speed.expect("speed"), 12.5 * KNOT, 1e-9, "speed");
    assert_angle_deg(
        vwr(&body("IIVWR", &VWR_FIELDS, &[(1, "L")])).angle,
        -75.0,
        "port",
    );
    // 180 on either side is +180; 0 on either side is positive zero.
    for side in ["L", "R"] {
        let v = vwr(&body("IIVWR", &VWR_FIELDS, &[(0, "180.0"), (1, side)]));
        assert_close(
            v.angle.expect("angle").radians(),
            std::f64::consts::PI,
            1e-12,
            side,
        );
        let v = vwr(&body("IIVWR", &VWR_FIELDS, &[(0, "0.0"), (1, side)]));
        let zero = v.angle.expect("angle").radians();
        assert!(
            zero == 0.0 && zero.is_sign_positive(),
            "zero on side {side}"
        );
    }
}

#[test]
fn vwr_angle_rules() {
    assert_eq!(
        vwr_with(&[(0, "180.1")]),
        Err(ParseError::OutOfRange(Field::WindAngle))
    );
    assert_eq!(
        vwr_with(&[(0, "-1.0")]),
        Err(ParseError::OutOfRange(Field::WindAngle))
    );
    assert_eq!(
        vwr_with(&[(0, "abc")]),
        Err(ParseError::InvalidNumber(Field::WindAngle))
    );
    for bad in ["", "X", "l", "LR"] {
        assert_eq!(
            vwr_with(&[(1, bad)]),
            Err(ParseError::InvalidHemisphere(Field::WindAngle)),
            "letter {bad:?}"
        );
    }
    // An empty value is absent whatever the letter says.
    for letter in ["", "X", "L"] {
        assert_eq!(
            vwr(&body("IIVWR", &VWR_FIELDS, &[(0, ""), (1, letter)])).angle,
            None
        );
    }
}

#[test]
fn vwr_speeds() {
    // Knots first, then m/s, then km/h.
    assert_close(vwr(VWR).speed.expect("knots"), 12.5 * KNOT, 1e-9, "knots");
    let v = vwr(&body("IIVWR", &VWR_FIELDS, &[(2, "")]));
    assert_close(v.speed.expect("m/s"), 6.4, 1e-12, "m/s");
    let v = vwr(&body("IIVWR", &VWR_FIELDS, &[(2, ""), (4, "")]));
    assert_close(v.speed.expect("km/h"), 23.2 / 3.6, 1e-12, "km/h");
    for (index, bad) in [(3, "M"), (3, ""), (5, "N"), (5, ""), (7, "M"), (7, "")] {
        assert_eq!(
            vwr_with(&[(index, bad)]),
            Err(ParseError::InvalidUnit(Field::WindSpeed)),
            "field {index} letter {bad:?}"
        );
    }
    for index in [2, 4, 6] {
        assert_eq!(
            vwr_with(&[(index, "-1.0")]),
            Err(ParseError::OutOfRange(Field::WindSpeed)),
            "field {index}"
        );
    }
    assert_eq!(vwr_with(&[(2, "30.0")]), Err(ParseError::InconsistentSpeed));
    assert_eq!(vwr_with(&[(6, "50.0")]), Err(ParseError::InconsistentSpeed));
}

#[test]
fn vwr_all_empty() {
    let empty = ["", "", "", "", "", "", "", ""];
    let v = vwr(&body("IIVWR", &empty, &[]));
    assert_eq!((v.angle, v.speed), (None, None));
}

// MTW: criterion 10

#[test]
fn mtw_example() {
    let m = mtw(MTW);
    assert_eq!(m.talker.as_str(), "II");
    assert_close(m.temperature.expect("temperature"), 291.65, 1e-9, "kelvin");
}

#[test]
fn mtw_rules() {
    let with = |edits: &[(usize, &str)]| parse_body(&body("IIMTW", &MTW_FIELDS, edits));
    for bad in ["F", "", "c", "CC"] {
        assert_eq!(
            with(&[(1, bad)]),
            Err(ParseError::InvalidUnit(Field::Temperature)),
            "unit {bad:?}"
        );
    }
    // Absolute zero is the lowest temperature there is.
    assert_close(
        mtw(&body("IIMTW", &MTW_FIELDS, &[(0, "-273.15")]))
            .temperature
            .expect("zero"),
        0.0,
        1e-9,
        "0 K",
    );
    assert_eq!(
        with(&[(0, "-273.16")]),
        Err(ParseError::OutOfRange(Field::Temperature))
    );
    assert_eq!(
        with(&[(0, "abc")]),
        Err(ParseError::InvalidNumber(Field::Temperature))
    );
    assert_eq!(
        mtw(&body("IIMTW", &MTW_FIELDS, &[(0, "")])).temperature,
        None
    );
    // An empty value and no unit is fine; a wrong unit is an error even next to an empty value.
    assert_eq!(
        mtw(&body("IIMTW", &MTW_FIELDS, &[(0, ""), (1, "")])).temperature,
        None
    );
    assert_eq!(
        with(&[(0, ""), (1, "F")]),
        Err(ParseError::InvalidUnit(Field::Temperature))
    );
}

// VHW: criterion 11

#[test]
fn vhw_example() {
    let v = vhw(VHW);
    assert_eq!(v.talker.as_str(), "II");
    assert_angle_deg(v.heading_true, 54.7, "true heading");
    assert_angle_deg(v.heading_magnetic, 34.4, "magnetic heading");
    assert_close(
        v.speed_through_water.expect("speed"),
        5.5 * KNOT,
        1e-9,
        "speed",
    );
    assert_close(5.5 * KNOT, 2.83, 1e-3, "the spec's figure");
}

#[test]
fn vhw_rules() {
    let v = vhw(&body("IIVHW", &VHW_FIELDS, &[(0, "360.0"), (2, "360.0")]));
    assert_eq!(v.heading_true.expect("true").radians(), 0.0);
    assert_eq!(v.heading_magnetic.expect("magnetic").radians(), 0.0);
    assert_eq!(
        vhw_with(&[(0, "360.1")]),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(
        vhw_with(&[(2, "-1.0")]),
        Err(ParseError::OutOfRange(Field::MagneticHeading))
    );
    for (index, bad, field) in [
        (1, "M", Field::Heading),
        (1, "", Field::Heading),
        (3, "T", Field::MagneticHeading),
        (3, "", Field::MagneticHeading),
        (5, "K", Field::Speed),
        (5, "", Field::Speed),
        (7, "N", Field::Speed),
        (7, "", Field::Speed),
    ] {
        assert_eq!(
            vhw_with(&[(index, bad)]),
            Err(ParseError::InvalidUnit(field)),
            "field {index} letter {bad:?}"
        );
    }
    // Knots first, then km/h; negative speeds and speeds that disagree are rejected.
    let v = vhw(&body("IIVHW", &VHW_FIELDS, &[(4, "")]));
    assert_close(
        v.speed_through_water.expect("km/h"),
        10.2 / 3.6,
        1e-12,
        "km/h",
    );
    assert_eq!(
        vhw_with(&[(4, "-1.0")]),
        Err(ParseError::OutOfRange(Field::Speed))
    );
    assert_eq!(
        vhw_with(&[(6, "-1.0")]),
        Err(ParseError::OutOfRange(Field::Speed))
    );
    assert_eq!(vhw_with(&[(6, "30.0")]), Err(ParseError::InconsistentSpeed));
}

// Criterion 12

#[test]
fn redundant_speeds_agree_within_their_precision() {
    // Knots against km/h, with m/s left empty.
    let pair =
        |knots: &str, kmh: &str| vwr_with(&[(2, knots), (4, ""), (5, ""), (6, kmh)]).map(|_| ());
    // Agree: the printed precision of each makes the ranges overlap.
    assert_eq!(pair("1.0", "1.85"), Ok(()));
    assert_eq!(pair("5.4", "10"), Ok(()));
    // 10 km/h is 5.40 kn, 0.2 kn from 5.2: more than VTG's fixed 0.1 kn, but 5.2 and 10 are each
    // printed coarsely enough to agree.
    assert_eq!(pair("5.2", "10"), Ok(()));
    // Disagree.
    assert_eq!(pair("6.0", "10"), Err(ParseError::InconsistentSpeed));
    assert_eq!(pair("5.0", "10"), Err(ParseError::InconsistentSpeed));
    assert_eq!(pair("1.0", "3.0"), Err(ParseError::InconsistentSpeed));
    // Knots against m/s, with km/h left empty.
    let pair =
        |knots: &str, ms: &str| vwr_with(&[(2, knots), (4, ms), (6, ""), (7, "")]).map(|_| ());
    assert_eq!(pair("1.0", "0.51"), Ok(()));
    assert_eq!(pair("12.5", "6.4"), Ok(()));
    assert_eq!(pair("1.0", "0.4"), Err(ParseError::InconsistentSpeed));
    assert_eq!(pair("1.0", "0.6"), Err(ParseError::InconsistentSpeed));
}

// --- SPEC-0010 (group 3: ROT, RSA, RPM, VLW, DBK, DBS) -----------------------------------------

fn rot(body: &str) -> Rot {
    match parse_body(body) {
        Ok(Sentence::Rot(r)) => r,
        other => panic!("expected a ROT from {body}, got {other:?}"),
    }
}

fn rot_data(r: &Rot) -> &RotData {
    match &r.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid ROT, got void"),
    }
}

fn rsa(body: &str) -> Rsa {
    match parse_body(body) {
        Ok(Sentence::Rsa(r)) => r,
        other => panic!("expected an RSA from {body}, got {other:?}"),
    }
}

fn rpm(body: &str) -> Rpm {
    match parse_body(body) {
        Ok(Sentence::Rpm(r)) => r,
        other => panic!("expected an RPM from {body}, got {other:?}"),
    }
}

fn rpm_data(r: &Rpm) -> &RpmData {
    match &r.status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid RPM, got void"),
    }
}

fn vlw(body: &str) -> Vlw {
    match parse_body(body) {
        Ok(Sentence::Vlw(v)) => v,
        other => panic!("expected a VLW from {body}, got {other:?}"),
    }
}

fn rot_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("HEROT", &ROT_FIELDS, edits))
}

fn rsa_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("ERRSA", &RSA_FIELDS, edits))
}

fn rpm_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("ERRPM", &RPM_FIELDS, edits))
}

fn vlw_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("VWVLW", &VLW_FIELDS, edits))
}

/// One nautical mile in metres, exactly.
const NAUTICAL_MILE: f64 = 1852.0;

// ROT: criteria 1 and 2

#[test]
fn rot_example() {
    let r = rot(ROT);
    assert_eq!(r.talker.as_str(), "HE");
    let rate = rot_data(&r).rate_of_turn.expect("rate");
    // 11.2 degrees per minute to port, in radians per second.
    assert_close(rate, -11.2 * std::f64::consts::PI / 10800.0, 1e-12, "rate");
    assert_close(rate, -0.0032579, 1e-7, "the spec's figure");
    // The bow turning to starboard is positive.
    let starboard = rot("HEROT,11.2,A");
    assert_close(
        rot_data(&starboard).rate_of_turn.expect("rate"),
        -rate,
        1e-12,
        "sign",
    );
}

#[test]
fn rot_void_and_ranges() {
    assert!(matches!(rot(ROT).status, Validity::Valid(_)), "guard");
    for status in ["V", "", "X", "a", "AA"] {
        // The rate is not read when the status says void, even if it is garbage.
        for rate in ["-11.2", "abc", "99999"] {
            assert_eq!(
                rot_with(&[(0, rate), (1, status)]),
                Ok(Sentence::Rot(Rot {
                    talker: rot(ROT).talker,
                    status: Validity::Void
                })),
                "status {status:?}, rate {rate:?}"
            );
        }
    }
    // The limit is 9999.9 degrees per minute either way.
    let limit = 9999.9 * std::f64::consts::PI / 10800.0;
    assert_close(
        rot_data(&rot("HEROT,9999.9,A")).rate_of_turn.expect("rate"),
        limit,
        1e-12,
        "upper limit",
    );
    assert_close(
        rot_data(&rot("HEROT,-9999.9,A"))
            .rate_of_turn
            .expect("rate"),
        -limit,
        1e-12,
        "lower limit",
    );
    for rate in ["10000.0", "-10000.0", "9999.91", "-9999.91"] {
        assert_eq!(
            rot_with(&[(0, rate)]),
            Err(ParseError::OutOfRange(Field::RateOfTurn)),
            "rate {rate:?}"
        );
    }
    assert_eq!(
        rot_with(&[(0, "abc")]),
        Err(ParseError::InvalidNumber(Field::RateOfTurn))
    );
    // Empty is absent, never zero; zero is a rate.
    assert_eq!(rot_data(&rot("HEROT,,A")).rate_of_turn, None);
    assert_eq!(rot_data(&rot("HEROT,0.0,A")).rate_of_turn, Some(0.0));
}

// RSA: criteria 3 and 4

#[test]
fn rsa_example() {
    let r = rsa(RSA);
    assert_eq!(r.talker.as_str(), "ER");
    assert_angle_deg(r.starboard, -5.0, "starboard rudder, 5 degrees to port");
    assert_angle_deg(r.port, 3.5, "port rudder, 3.5 degrees to starboard");
    assert_close(
        r.starboard.expect("angle").radians(),
        -0.0873,
        1e-4,
        "the spec's figure",
    );
}

#[test]
fn rsa_each_rudder_has_its_own_status() {
    assert!(
        rsa(RSA).starboard.is_some() && rsa(RSA).port.is_some(),
        "guard"
    );
    for status in ["V", "", "X", "a", "AA"] {
        // A bad status on the starboard rudder removes that rudder only, whatever its angle says.
        for angle in ["-5.0", "abc", "999"] {
            let r = rsa(&body("ERRSA", &RSA_FIELDS, &[(0, angle), (1, status)]));
            assert_eq!(
                r.starboard, None,
                "starboard, status {status:?}, angle {angle:?}"
            );
            assert_angle_deg(r.port, 3.5, "port rudder is read as usual");
        }
        for angle in ["3.5", "abc", "999"] {
            let r = rsa(&body("ERRSA", &RSA_FIELDS, &[(2, angle), (3, status)]));
            assert_eq!(r.port, None, "port, status {status:?}, angle {angle:?}");
            assert_angle_deg(r.starboard, -5.0, "starboard rudder is read as usual");
        }
    }
    let both = rsa(&body("ERRSA", &RSA_FIELDS, &[(1, "V"), (3, "V")]));
    assert_eq!((both.starboard, both.port), (None, None));
    // Straight ahead is an angle, not an absent value.
    let zero = rsa(&body("ERRSA", &RSA_FIELDS, &[(0, "0.0"), (2, "0.0")]));
    assert_angle_deg(zero.starboard, 0.0, "starboard zero");
    assert_angle_deg(zero.port, 0.0, "port zero");
}

#[test]
fn rsa_ranges() {
    // 180 degrees either way is the limit, for each rudder.
    for (index, rudder) in [(0usize, "starboard"), (2, "port")] {
        for (text, degrees) in [("180.0", 180.0), ("-180.0", -180.0)] {
            let r = rsa(&body("ERRSA", &RSA_FIELDS, &[(index, text)]));
            let angle = if index == 0 { r.starboard } else { r.port };
            assert_angle_deg(angle, degrees, rudder);
        }
        for text in ["180.1", "-180.1", "360.0"] {
            assert_eq!(
                rsa_with(&[(index, text)]),
                Err(ParseError::OutOfRange(Field::RudderAngle)),
                "{rudder} {text:?}"
            );
        }
        assert_eq!(
            rsa_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(Field::RudderAngle)),
            "{rudder}"
        );
        // Empty with status A is absent.
        let r = rsa(&body("ERRSA", &RSA_FIELDS, &[(index, "")]));
        assert_eq!(
            if index == 0 { r.starboard } else { r.port },
            None,
            "{rudder}"
        );
    }
    // A boat with one rudder sends the port fields empty.
    let single = rsa("ERRSA,-5.0,A,,");
    assert_angle_deg(single.starboard, -5.0, "the only rudder");
    assert_eq!(single.port, None);
}

// RPM: criteria 5 and 6

#[test]
fn rpm_example() {
    let r = rpm(RPM);
    assert_eq!(r.talker.as_str(), "ER");
    let data = rpm_data(&r);
    assert_eq!(data.source, Some(RpmSource::Shaft));
    assert_eq!(data.number, Some(1));
    assert_close(
        data.speed.expect("speed"),
        740.0 / 60.0,
        1e-12,
        "740 rpm in hertz",
    );
    assert_close(
        data.speed.expect("speed"),
        12.333,
        1e-3,
        "the spec's figure",
    );
    assert_close(data.pitch.expect("pitch"), 0.5, 1e-12, "pitch");
    let engine = rpm("ERRPM,E,2,1500.0,-100.0,A");
    assert_eq!(rpm_data(&engine).source, Some(RpmSource::Engine));
    assert_eq!(engine.void_source, None);
    assert_close(
        rpm_data(&engine).pitch.expect("pitch"),
        -1.0,
        1e-12,
        "full astern",
    );
}

#[test]
fn rpm_void_and_rules() {
    assert!(matches!(rpm(RPM).status, Validity::Valid(_)), "guard");
    for status in ["V", "", "X", "a", "AA"] {
        // Nothing else is read: garbage in every other field is not an error.
        // Only what it is about is kept, if it can be read.
        let garbage = [(0, "Z"), (1, "x"), (2, "-5"), (3, "999"), (4, status)];
        let half = [(1, "x"), (4, status)];
        for (edits, void_source) in [
            (&garbage[..], None),
            (&half[..], None),
            (&[(0, ""), (4, status)][..], None),
            (&[(1, ""), (4, status)][..], None),
            (&[(4, status)][..], Some((RpmSource::Shaft, 1))),
            (
                &[(0, "E"), (1, "2"), (4, status)][..],
                Some((RpmSource::Engine, 2)),
            ),
        ] {
            assert_eq!(
                parse_body(&body("ERRPM", &RPM_FIELDS, edits)),
                Ok(Sentence::Rpm(Rpm {
                    talker: rpm(RPM).talker,
                    status: Validity::Void,
                    void_source,
                })),
                "status {status:?}"
            );
        }
    }
    // Source: S or E as typed; empty is absent; anything else is an error.
    for bad in ["X", "s", "e", "SE", "1"] {
        assert_eq!(
            rpm_with(&[(0, bad)]),
            Err(ParseError::InvalidIndicator(Field::Source)),
            "source {bad:?}"
        );
    }
    assert_eq!(
        rpm_data(&rpm(&body("ERRPM", &RPM_FIELDS, &[(0, "")]))).source,
        None
    );
    // Number: a whole number from 0 to 255.
    for (text, expected) in [("0", 0u8), ("255", 255)] {
        let r = rpm(&body("ERRPM", &RPM_FIELDS, &[(1, text)]));
        assert_eq!(rpm_data(&r).number, Some(expected));
    }
    assert_eq!(
        rpm_with(&[(1, "256")]),
        Err(ParseError::OutOfRange(Field::Number))
    );
    for bad in ["-1", "1a", "1.0", "+1"] {
        assert_eq!(
            rpm_with(&[(1, bad)]),
            Err(ParseError::InvalidNumber(Field::Number)),
            "number {bad:?}"
        );
    }
    assert_eq!(
        rpm_data(&rpm(&body("ERRPM", &RPM_FIELDS, &[(1, "")]))).number,
        None
    );
    // Speed: not negative; zero is a speed.
    assert_eq!(
        rpm_with(&[(2, "-1.0")]),
        Err(ParseError::OutOfRange(Field::Revolutions))
    );
    assert_eq!(
        rpm_with(&[(2, "abc")]),
        Err(ParseError::InvalidNumber(Field::Revolutions))
    );
    assert_eq!(
        rpm_data(&rpm(&body("ERRPM", &RPM_FIELDS, &[(2, "0")]))).speed,
        Some(0.0)
    );
    assert_eq!(
        rpm_data(&rpm(&body("ERRPM", &RPM_FIELDS, &[(2, "")]))).speed,
        None
    );
    // Pitch: -100 to 100 percent, as a ratio; negative is astern.
    for (text, ratio) in [("100", 1.0), ("-100", -1.0), ("-50.0", -0.5), ("0", 0.0)] {
        let r = rpm(&body("ERRPM", &RPM_FIELDS, &[(3, text)]));
        assert_close(rpm_data(&r).pitch.expect("pitch"), ratio, 1e-12, text);
    }
    for bad in ["100.1", "-100.1", "1000"] {
        assert_eq!(
            rpm_with(&[(3, bad)]),
            Err(ParseError::OutOfRange(Field::Pitch)),
            "pitch {bad:?}"
        );
    }
    assert_eq!(
        rpm_with(&[(3, "abc")]),
        Err(ParseError::InvalidNumber(Field::Pitch))
    );
    assert_eq!(
        rpm_data(&rpm(&body("ERRPM", &RPM_FIELDS, &[(3, "")]))).pitch,
        None
    );
}

// VLW: criteria 7 to 9

#[test]
fn vlw_example() {
    let v = vlw(VLW);
    assert_eq!(v.talker.as_str(), "VW");
    assert_close(
        v.water_total.expect("total"),
        123.4 * NAUTICAL_MILE,
        1e-6,
        "total",
    );
    assert_close(
        v.water_since_reset.expect("trip"),
        5.6 * NAUTICAL_MILE,
        1e-6,
        "since reset",
    );
    assert_close(
        v.water_total.expect("total"),
        228_537.0,
        1.0,
        "the spec's figure",
    );
    assert_close(
        v.water_since_reset.expect("trip"),
        10_371.0,
        1.0,
        "the spec's figure",
    );
    assert_eq!((v.ground_total, v.ground_since_reset), (None, None));
}

#[test]
fn vlw_ground_distances() {
    let v = vlw(VLW_FULL);
    assert_close(
        v.water_total.expect("total"),
        123.4 * NAUTICAL_MILE,
        1e-6,
        "water total",
    );
    assert_close(
        v.water_since_reset.expect("trip"),
        5.6 * NAUTICAL_MILE,
        1e-6,
        "water trip",
    );
    assert_close(
        v.ground_total.expect("total"),
        200.0 * NAUTICAL_MILE,
        1e-6,
        "ground total",
    );
    assert_close(
        v.ground_since_reset.expect("trip"),
        7.8 * NAUTICAL_MILE,
        1e-6,
        "ground trip",
    );
}

#[test]
fn vlw_field_count() {
    assert!(
        parse_body(VLW).is_ok() && parse_body(VLW_FULL).is_ok(),
        "guard"
    );
    let first = |n: usize| format!("VWVLW,{}", VLW_FIELDS[..n].join(","));
    for n in [4, 8] {
        assert!(parse_body(&first(n)).is_ok(), "{n} fields");
    }
    for n in [5, 6, 7] {
        assert_eq!(
            parse_body(&first(n)),
            Err(ParseError::FieldCount { found: n }),
            "{n} fields"
        );
    }
    assert_eq!(
        parse_body(&first(3)),
        Err(ParseError::FieldCount { found: 3 })
    );
    let nine = format!("{},", first(8));
    assert_eq!(parse_body(&nine), Err(ParseError::FieldCount { found: 9 }));
}

#[test]
fn vlw_unit_and_range() {
    let unit = ParseError::InvalidUnit(Field::Distance);
    // Each of the four letters must be N, also when its value is empty.
    for index in [1usize, 3, 5, 7] {
        for letter in ["K", "M", "n", "NN", "X"] {
            assert_eq!(
                vlw_with(&[(index, letter)]),
                Err(unit),
                "letter {letter:?} at {index}"
            );
            assert_eq!(
                vlw_with(&[(index - 1, ""), (index, letter)]),
                Err(unit),
                "letter {letter:?} next to an empty value at {index}"
            );
        }
        // A value needs its letter; an empty value with an empty letter is absent.
        assert_eq!(
            vlw_with(&[(index, "")]),
            Err(unit),
            "missing letter at {index}"
        );
        assert!(
            vlw_with(&[(index - 1, ""), (index, "")]).is_ok(),
            "empty value and letter at {index}"
        );
    }
    // A distance is not negative; zero is a distance.
    for index in [0usize, 2, 4, 6] {
        assert_eq!(
            vlw_with(&[(index, "-0.1")]),
            Err(ParseError::OutOfRange(Field::Distance)),
            "negative at {index}"
        );
        assert_eq!(
            vlw_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(Field::Distance)),
            "text at {index}"
        );
    }
    assert_eq!(
        vlw(&body("VWVLW", &VLW_FIELDS, &[(0, "0.0")])).water_total,
        Some(0.0)
    );
}

// DBK and DBS: criterion 10

/// The depth of a DBT, DBK or DBS, whichever the body is.
fn any_depth(body: &str) -> Result<Option<f64>, ParseError> {
    match parse_body(body)? {
        Sentence::Dbt(d) => Ok(d.depth),
        Sentence::Dbk(d) => Ok(d.depth),
        Sentence::Dbs(d) => Ok(d.depth),
        other => panic!("expected a depth sentence from {body}, got {other:?}"),
    }
}

#[test]
fn dbk_and_dbs_decode_like_dbt() {
    let cases = [
        "{a},34.4,f,10.0,M,5.7,F",
        "{a},34.4,f,,M,5.7,F",
        "{a},,f,,M,5.7,F",
        "{a},10.0,f,,M,,F",
        "{a},,f,,M,1.0,F",
        "{a},,f,,M,,F",
        "{a},,f,-1.0,M,,F",
        "{a},-3.0,f,,M,,F",
        "{a},,f,,M,-1.0,F",
        "{a},34.4,m,10.0,M,5.7,F",
        "{a},34.4,f,10.0,m,5.7,F",
        "{a},34.4,f,10.0,M,5.7,f",
        "{a},34.4,,10.0,M,5.7,F",
        "{a},abc,f,10.0,M,5.7,F",
    ];
    for case in cases {
        let dbt = any_depth(&case.replace("{a}", "SDDBT"));
        for address in ["SDDBK", "SDDBS"] {
            assert_eq!(
                any_depth(&case.replace("{a}", address)),
                dbt,
                "{address} like DBT for {case}"
            );
        }
    }
    // Guards: DBT's own results are the values the spec describes, so "like DBT" is not "like
    // nothing".
    assert_eq!(any_depth("SDDBK,34.4,f,10.0,M,5.7,F"), Ok(Some(10.0)));
    assert_eq!(
        any_depth("SDDBS,,f,-1.0,M,,F"),
        Err(ParseError::OutOfRange(Field::Depth))
    );
    assert_eq!(
        any_depth("SDDBK,34.4,x,10.0,M,5.7,F"),
        Err(ParseError::InvalidUnit(Field::Depth))
    );
    // Each type comes back as itself.
    assert!(matches!(parse_body(DBK), Ok(Sentence::Dbk(_))));
    assert!(matches!(parse_body(DBS), Ok(Sentence::Dbs(_))));
    assert!(matches!(parse_body(DBT), Ok(Sentence::Dbt(_))));
    let Ok(Sentence::Dbk(d)) = parse_body("SDDBK,,f,,M,5.7,F") else {
        panic!("a DBK")
    };
    assert_eq!(d.talker.as_str(), "SD");
    assert_close(d.depth.expect("depth"), 5.7 * FATHOM, 1e-12, "fathoms");
}

// --- SPEC-0011 (group 4: GSA, GST, OSD) ---------------------------------------------------------

fn gsa(body: &str) -> Gsa {
    match parse_body(body) {
        Ok(Sentence::Gsa(g)) => g,
        other => panic!("expected a GSA from {body}, got {other:?}"),
    }
}

fn gst(body: &str) -> Gst {
    match parse_body(body) {
        Ok(Sentence::Gst(g)) => g,
        other => panic!("expected a GST from {body}, got {other:?}"),
    }
}

fn osd(body: &str) -> Osd {
    match parse_body(body) {
        Ok(Sentence::Osd(o)) => o,
        other => panic!("expected an OSD from {body}, got {other:?}"),
    }
}

fn gsa_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("GNGSA", &GSA_FIELDS, edits))
}

fn gst_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("GPGST", &GST_FIELDS, edits))
}

fn osd_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("IIOSD", &OSD_FIELDS, edits))
}

// GSA: criteria 1 to 4

#[test]
fn gsa_example() {
    let g = gsa(GSA);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!(g.selection, Some(GsaSelection::Automatic));
    assert_eq!(g.fix, Some(GsaFix::Fix3d));
    assert_eq!(g.satellites, vec![4, 5, 9, 12, 24]);
    assert_eq!(g.pdop, Some(2.1));
    assert_eq!(g.hdop, Some(1.2));
    assert_eq!(g.vdop, Some(1.7));
    assert_eq!(g.system_id, None);
}

#[test]
fn gsa_system_id() {
    let g = gsa(GSA_SYSTEM);
    assert_eq!(g.talker.as_str(), "GN");
    assert_eq!(g.satellites, vec![65, 66, 67, 81]);
    assert_eq!(g.system_id, Some(2));
    // The number is kept as sent, whatever it is.
    for (text, expected) in [("0", 0u8), ("6", 6), ("255", 255)] {
        let g = gsa(&body("GNGSA", &GSA_FIELDS, &[(17, text)]));
        assert_eq!(g.system_id, Some(expected), "system {text}");
    }
    assert_eq!(
        gsa(&body("GNGSA", &GSA_FIELDS, &[(17, "")])).system_id,
        None
    );
    assert_eq!(
        gsa_with(&[(17, "256")]),
        Err(ParseError::OutOfRange(Field::System))
    );
    for bad in ["-1", "a", "+1", "-1.5"] {
        assert_eq!(
            gsa_with(&[(17, bad)]),
            Err(if bad == "-1.5" {
                ParseError::OutOfRange(Field::System)
            } else {
                ParseError::InvalidNumber(Field::System)
            }),
            "system {bad:?}"
        );
    }
    // The sentence of NMEA 4.0 and earlier has no system field and gives none.
    let seventeen: Vec<&str> = GSA_FIELDS[..17].to_vec();
    assert_eq!(
        gsa(&format!("GNGSA,{}", seventeen.join(","))).system_id,
        None
    );
}

#[test]
fn gsa_modes() {
    assert_eq!(gsa(GSA).selection, Some(GsaSelection::Automatic));
    let manual = gsa(&body("GNGSA", &GSA_FIELDS, &[(0, "M")]));
    assert_eq!(manual.selection, Some(GsaSelection::Manual));
    assert_eq!(gsa(&body("GNGSA", &GSA_FIELDS, &[(0, "")])).selection, None);
    for bad in ["X", "a", "m", "MA", "1"] {
        assert_eq!(
            gsa_with(&[(0, bad)]),
            Err(ParseError::InvalidIndicator(Field::Mode)),
            "selection {bad:?}"
        );
    }
    for (text, expected) in [
        ("1", GsaFix::NoFix),
        ("2", GsaFix::Fix2d),
        ("3", GsaFix::Fix3d),
    ] {
        let g = gsa(&body("GNGSA", &GSA_FIELDS, &[(1, text)]));
        assert_eq!(g.fix, Some(expected), "fix {text}");
    }
    assert_eq!(gsa(&body("GNGSA", &GSA_FIELDS, &[(1, "")])).fix, None);
    for bad in ["0", "4", "9", "10", "255"] {
        assert_eq!(
            gsa_with(&[(1, bad)]),
            Err(ParseError::OutOfRange(Field::FixMode)),
            "fix {bad:?}"
        );
    }
    for bad in ["a", "-1", "1.0", "+2", "256"] {
        let expected = if bad == "256" {
            ParseError::OutOfRange(Field::FixMode)
        } else {
            ParseError::InvalidNumber(Field::FixMode)
        };
        assert_eq!(gsa_with(&[(1, bad)]), Err(expected), "fix {bad:?}");
    }
}

#[test]
fn gsa_no_fix_is_not_void() {
    let g = gsa("GPGSA,A,1,,,,,,,,,,,,,99.99,99.99,99.99");
    assert_eq!(g.fix, Some(GsaFix::NoFix));
    assert!(g.satellites.is_empty());
    assert_eq!(
        (g.pdop, g.hdop, g.vdop),
        (Some(99.99), Some(99.99), Some(99.99))
    );
}

#[test]
fn gsa_satellites_and_dilutions() {
    // Twelve slots, empty ones skipped, order kept.
    let g = gsa("GPGSA,A,3,65,,3,,,40,,,,,,,1.0,1.0,1.0");
    assert_eq!(g.satellites, vec![65, 3, 40]);
    let full = gsa("GNGSA,A,3,01,02,03,04,05,06,07,08,09,10,11,12,1.0,1.0,1.0");
    assert_eq!(full.satellites, (1..=12).collect::<Vec<u16>>());
    // 0 to 999.
    for (text, expected) in [("0", 0u16), ("999", 999)] {
        let g = gsa(&body("GNGSA", &GSA_FIELDS, &[(2, text)]));
        assert_eq!(g.satellites[0], expected);
    }
    for slot in 2..=13usize {
        assert_eq!(
            gsa_with(&[(slot, "1000")]),
            Err(ParseError::OutOfRange(Field::Satellite)),
            "slot {slot}"
        );
        for bad in ["-1", "1.5", "a", "+4"] {
            assert_eq!(
                gsa_with(&[(slot, bad)]),
                Err(ParseError::InvalidNumber(Field::Satellite)),
                "slot {slot} {bad:?}"
            );
        }
    }
    // Each dilution on its own.
    for (index, name) in [(14usize, "pdop"), (15, "hdop"), (16, "vdop")] {
        assert_eq!(
            gsa_with(&[(index, "-0.1")]),
            Err(ParseError::OutOfRange(Field::Dilution)),
            "{name}"
        );
        assert_eq!(
            gsa_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(Field::Dilution)),
            "{name}"
        );
        let zero = gsa(&body("GNGSA", &GSA_FIELDS, &[(index, "0.0")]));
        let value = match index {
            14 => zero.pdop,
            15 => zero.hdop,
            _ => zero.vdop,
        };
        assert_eq!(value, Some(0.0), "{name} zero");
        let empty = gsa(&body("GNGSA", &GSA_FIELDS, &[(index, "")]));
        let value = match index {
            14 => empty.pdop,
            15 => empty.hdop,
            _ => empty.vdop,
        };
        assert_eq!(value, None, "{name} empty");
    }
}

// GST: criteria 5 and 6

#[test]
fn gst_example() {
    let g = gst(GST);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!(
        g.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_eq!(g.rms, Some(1.6));
    assert_eq!(g.semi_major, Some(2.4));
    assert_eq!(g.semi_minor, Some(1.5));
    assert_angle_deg(g.orientation, 87.0, "orientation");
    assert_eq!(g.latitude_deviation, Some(2.1));
    assert_eq!(g.longitude_deviation, Some(1.7));
    assert_eq!(g.altitude_deviation, Some(3.9));
}

#[test]
fn gst_values_are_independent() {
    assert!(gst(GST).rms.is_some(), "guard");
    for index in 0..8usize {
        let g = gst(&body("GPGST", &GST_FIELDS, &[(index, "")]));
        let reference = gst(GST);
        // Exactly the emptied value is absent.
        let present = [
            g.time.is_some(),
            g.rms.is_some(),
            g.semi_major.is_some(),
            g.semi_minor.is_some(),
            g.orientation.is_some(),
            g.latitude_deviation.is_some(),
            g.longitude_deviation.is_some(),
            g.altitude_deviation.is_some(),
        ];
        for (i, is_present) in present.iter().enumerate() {
            assert_eq!(*is_present, i != index, "value {i} with {index} emptied");
        }
        // The others are unchanged.
        if index != 1 {
            assert_eq!(g.rms, reference.rms);
        }
        if index != 7 {
            assert_eq!(g.altitude_deviation, reference.altitude_deviation);
        }
    }
}

#[test]
fn gst_ranges() {
    // The six lengths are not negative; zero is a length.
    for index in [1usize, 2, 3, 5, 6, 7] {
        assert_eq!(
            gst_with(&[(index, "-0.1")]),
            Err(ParseError::OutOfRange(Field::Deviation)),
            "value {index}"
        );
        assert_eq!(
            gst_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(Field::Deviation)),
            "value {index}"
        );
        assert!(gst_with(&[(index, "0.0")]).is_ok(), "zero at {index}");
        // No upper bound (SPEC-0011 Decision 5): a later "sensible limit" must change the spec.
        assert!(gst_with(&[(index, "99999.9")]).is_ok(), "large at {index}");
    }
    // Orientation: 0 to 360, and 360 is 0.
    assert_angle_deg(
        gst(&body("GPGST", &GST_FIELDS, &[(4, "360.0")])).orientation,
        0.0,
        "360",
    );
    assert_angle_deg(
        gst(&body("GPGST", &GST_FIELDS, &[(4, "0.0")])).orientation,
        0.0,
        "0",
    );
    for bad in ["360.1", "-360.1"] {
        assert_eq!(
            gst_with(&[(4, bad)]),
            Err(ParseError::OutOfRange(Field::Orientation)),
            "orientation {bad:?}"
        );
    }
    assert_eq!(
        gst_with(&[(4, "abc")]),
        Err(ParseError::InvalidNumber(Field::Orientation))
    );
    // The time is read like every other time.
    for bad in ["250000", "126000", "12", "abc"] {
        assert_eq!(
            gst_with(&[(0, bad)]),
            Err(ParseError::InvalidTime),
            "time {bad:?}"
        );
    }
}

// --- SPEC-0060 (GBS and GRS) --------------------------------------------------------------------

fn gbs(body: &str) -> Gbs {
    match parse_body(body) {
        Ok(Sentence::Gbs(g)) => g,
        other => panic!("expected a GBS from {body}, got {other:?}"),
    }
}

fn grs(body: &str) -> Grs {
    match parse_body(body) {
        Ok(Sentence::Grs(g)) => g,
        other => panic!("expected a GRS from {body}, got {other:?}"),
    }
}

fn clock(hour: u8, minute: u8, second: f64) -> Option<UtcTime> {
    Some(UtcTime {
        hour,
        minute,
        second,
    })
}

#[test]
fn gbs_with_and_without_the_ids_of_nmea_4_10() {
    let g = gbs(GBS_SYSTEM);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!(g.time, clock(23, 54, 58.0));
    assert_eq!(
        (g.latitude_error, g.longitude_error, g.altitude_error),
        (Some(1.4), Some(1.3), Some(3.1))
    );
    assert_eq!((g.satellite, g.missed_detection), (Some(3), Some(0.2)));
    assert_eq!((g.bias, g.bias_deviation), (Some(-21.4), Some(3.8)));
    assert_eq!((g.system_id, g.signal_id.as_deref()), (Some(1), Some("0")));

    let old = gbs(GBS);
    assert_eq!((old.satellite, old.bias), (Some(26), Some(37.2)));
    assert_eq!((old.system_id, old.signal_id), (None, None));
}

#[test]
fn gbs_errors_may_have_a_sign_and_no_suspect_is_absent() {
    let g = gbs("GPGBS,015509.00,-0.031,-0.186,0.219,19,0.000,-0.354,6.972");
    assert_eq!(
        (g.latitude_error, g.longitude_error, g.altitude_error),
        (Some(-0.031), Some(-0.186), Some(0.219))
    );
    let none = gbs("GNGBS,235503.00,1.6,1.4,3.2,,,,,,");
    assert_eq!(none.satellite, None);
    assert_eq!((none.bias, none.bias_deviation), (None, None));
    assert_eq!(none.altitude_error, Some(3.2));
}

#[test]
fn gbs_rejects_what_it_cannot_read() {
    let with = |index, text| parse_body(&body("GPGBS", &GBS_FIELDS, &[(index, text)]));
    for (index, text, error) in [
        (0, "250000", ParseError::InvalidTime),
        (1, "a", ParseError::InvalidNumber(Field::Error)),
        (2, "a", ParseError::InvalidNumber(Field::Error)),
        (3, "a", ParseError::InvalidNumber(Field::Error)),
        (4, "1000", ParseError::OutOfRange(Field::Satellite)),
        (5, "-0.1", ParseError::OutOfRange(Field::Probability)),
        (6, "a", ParseError::InvalidNumber(Field::Bias)),
        (7, "-0.1", ParseError::OutOfRange(Field::Deviation)),
        (8, "256", ParseError::OutOfRange(Field::System)),
        (9, "123", ParseError::InvalidIndicator(Field::SignalId)),
    ] {
        assert_eq!(with(index, text), Err(error), "field {index} {text:?}");
    }
    // One ID without the other is no layout of any version.
    assert_eq!(
        parse_body("GPGBS,131529.00,0.7,0.5,1.0,26,,37.2,20.5,1"),
        Err(ParseError::FieldCount { found: 9 })
    );
}

#[test]
fn grs_keeps_the_place_of_each_residual() {
    let g = grs(GRS_SYSTEM);
    assert_eq!(g.talker.as_str(), "GN");
    assert_eq!(g.time, clock(10, 41, 48.0));
    assert_eq!(g.mode, Some(GrsMode::Recomputed));
    let mut expected = [None; 12];
    expected[1] = Some(0.0);
    expected[2] = Some(2.5);
    expected[3] = Some(0.0);
    expected[5] = Some(2.8);
    assert_eq!(g.residuals, expected);
    assert_eq!((g.system_id, g.signal_id.as_deref()), (Some(1), Some("5")));

    let old = grs(GRS);
    assert_eq!(old.residuals[0], Some(-0.33));
    assert_eq!(old.residuals[7], Some(17.0));
    assert_eq!(old.residuals[8..], [None; 4]);
    assert_eq!((old.system_id, old.signal_id), (None, None));
}

#[test]
fn grs_modes_and_rejections() {
    let g = grs(&body("GLGRS", &GRS_FIELDS, &[]));
    assert_eq!(g.mode, Some(GrsMode::UsedInFix));
    assert_eq!(g.residuals[11], Some(-9.5));
    assert_eq!((g.system_id, g.signal_id.as_deref()), (Some(2), Some("A")));
    for (index, text, error) in [
        (0, "126000", ParseError::InvalidTime),
        (1, "2", ParseError::InvalidIndicator(Field::Mode)),
        (2, "a", ParseError::InvalidNumber(Field::Residual)),
        (13, "a", ParseError::InvalidNumber(Field::Residual)),
        (14, "a", ParseError::InvalidNumber(Field::System)),
        (15, "-", ParseError::InvalidIndicator(Field::SignalId)),
    ] {
        assert_eq!(
            parse_body(&body("GLGRS", &GRS_FIELDS, &[(index, text)])),
            Err(error),
            "field {index} {text:?}"
        );
    }
    assert_eq!(
        parse_body(&format!("GLGRS,{}", GRS_FIELDS[..15].join(","))),
        Err(ParseError::FieldCount { found: 15 })
    );
}

#[test]
fn a_gst_has_no_system_or_signal_id() {
    // No source gives it one; a longer GST is not guessed at (SPEC-0060).
    assert_eq!(
        parse_body(&format!("{GST},1,0")),
        Err(ParseError::FieldCount { found: 10 })
    );
}

// --- SPEC-0011, OSD: criteria 7 to 11

#[test]
fn osd_example() {
    let o = osd(OSD);
    assert_eq!(o.talker.as_str(), "II");
    assert_angle_deg(o.heading, 274.1, "heading");
    assert_angle_deg(o.course, 270.5, "course");
    assert_eq!(o.course_reference, Some(OsdReference::Water));
    assert_close(o.speed.expect("speed"), 5.5 * KNOT, 1e-9, "speed");
    assert_close(o.speed.expect("speed"), 2.8294, 1e-4, "the spec's figure");
    assert_eq!(o.speed_reference, Some(OsdReference::Water));
    assert_angle_deg(o.set, 90.0, "set");
    assert_close(o.drift.expect("drift"), 0.8 * KNOT, 1e-9, "drift");
    assert_close(o.drift.expect("drift"), 0.4116, 1e-4, "the spec's figure");
}

#[test]
fn osd_heading_status() {
    assert!(osd(OSD).heading.is_some(), "guard");
    for status in ["V", "", "X", "a", "AA"] {
        // Whatever the heading holds, it is not read; the rest is.
        for heading in ["274.1", "abc", "999"] {
            let o = osd(&body("IIOSD", &OSD_FIELDS, &[(0, heading), (1, status)]));
            assert_eq!(o.heading, None, "status {status:?}, heading {heading:?}");
            assert_angle_deg(o.course, 270.5, "course is read as usual");
            assert_eq!(o.speed_reference, Some(OsdReference::Water));
            assert!(o.speed.is_some() && o.drift.is_some() && o.set.is_some());
        }
    }
}

#[test]
fn osd_references() {
    for (letter, expected) in [
        ("B", OsdReference::BottomTrack),
        ("M", OsdReference::Manual),
        ("W", OsdReference::Water),
        ("R", OsdReference::Radar),
        ("P", OsdReference::PositioningSystem),
    ] {
        let o = osd(&body("IIOSD", &OSD_FIELDS, &[(3, letter), (5, letter)]));
        assert_eq!(o.course_reference, Some(expected), "course {letter}");
        assert_eq!(o.speed_reference, Some(expected), "speed {letter}");
    }
    for index in [3usize, 5] {
        for bad in ["X", "w", "WW", "1"] {
            assert_eq!(
                osd_with(&[(index, bad)]),
                Err(ParseError::InvalidIndicator(Field::Reference)),
                "reference {bad:?} at {index}"
            );
        }
        let o = osd(&body("IIOSD", &OSD_FIELDS, &[(index, "")]));
        let value = if index == 3 {
            o.course_reference
        } else {
            o.speed_reference
        };
        assert_eq!(value, None);
    }
}

#[test]
fn osd_speed_unit() {
    for (letter, metres_per_second) in [("K", 1.0 / 3.6), ("N", KNOT), ("S", STATUTE_MILE / 3600.0)]
    {
        let o = osd(&body(
            "IIOSD",
            &OSD_FIELDS,
            &[(4, "5.0"), (7, "2.0"), (8, letter)],
        ));
        assert_close(
            o.speed.expect("speed"),
            5.0 * metres_per_second,
            1e-9,
            letter,
        );
        assert_close(
            o.drift.expect("drift"),
            2.0 * metres_per_second,
            1e-9,
            letter,
        );
    }
    let unit = Err(ParseError::InvalidUnit(Field::Speed));
    // A value needs its letter, whichever of the two it is.
    assert_eq!(osd_with(&[(8, "")]), unit);
    assert_eq!(osd_with(&[(7, ""), (8, "")]), unit);
    assert_eq!(osd_with(&[(4, ""), (8, "")]), unit);
    // A letter must be one of the three, also next to empty values.
    for bad in ["X", "n", "KK", "M"] {
        assert_eq!(osd_with(&[(8, bad)]), unit, "letter {bad:?}");
        assert_eq!(
            osd_with(&[(4, ""), (7, ""), (8, bad)]),
            unit,
            "letter {bad:?} next to empty values"
        );
    }
    // Empty letter, empty speed and drift: fine.
    let o = osd(&body("IIOSD", &OSD_FIELDS, &[(4, ""), (7, ""), (8, "")]));
    assert_eq!((o.speed, o.drift), (None, None));
}

#[test]
fn osd_ranges() {
    for (index, field) in [
        (0usize, Field::Heading),
        (2, Field::Course),
        (6, Field::Set),
    ] {
        assert_eq!(
            osd_with(&[(index, "360.1")]),
            Err(ParseError::OutOfRange(field)),
            "{field:?}"
        );
        assert_eq!(
            osd_with(&[(index, "-0.1")]),
            Err(ParseError::OutOfRange(field)),
            "{field:?}"
        );
        assert_eq!(
            osd_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(field)),
            "{field:?}"
        );
        let o = osd(&body("IIOSD", &OSD_FIELDS, &[(index, "360.0")]));
        let angle = match index {
            0 => o.heading,
            2 => o.course,
            _ => o.set,
        };
        assert_angle_deg(angle, 0.0, "360 is 0");
        let o = osd(&body("IIOSD", &OSD_FIELDS, &[(index, "")]));
        let angle = match index {
            0 => o.heading,
            2 => o.course,
            _ => o.set,
        };
        assert_eq!(angle, None, "{field:?} empty");
    }
    for (index, field) in [(4usize, Field::Speed), (7, Field::Drift)] {
        assert_eq!(
            osd_with(&[(index, "-0.1")]),
            Err(ParseError::OutOfRange(field)),
            "{field:?}"
        );
        assert_eq!(
            osd_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(field)),
            "{field:?}"
        );
        let o = osd(&body("IIOSD", &OSD_FIELDS, &[(index, "0.0")]));
        let value = if index == 4 { o.speed } else { o.drift };
        assert_eq!(value, Some(0.0), "{field:?} zero");
    }
}

// --- SPEC-0013 (group 6: APB, BOD, BWC, BWR, RMB, WPL, XTE, WCV, ZTG, AAM) -----------------------

/// The values of a sentence that must not be void.
fn valid<T>(status: &Validity<T>) -> &T {
    match status {
        Validity::Valid(data) => data,
        Validity::Void => panic!("expected a valid sentence, got void"),
    }
}

fn waypoint_bearing_absent(data: &WaypointBearingData, case: &str) -> bool {
    match case {
        "time" => data.time.is_none(),
        "position" => data.position.is_none(),
        "bearing_true" => data.bearing_true.is_none(),
        "bearing_magnetic" => data.bearing_magnetic.is_none(),
        "distance" => data.distance.is_none(),
        "waypoint" => data.waypoint.is_none(),
        "mode" => data.mode.is_none(),
        other => panic!("no absent-field check for BWC / {other}"),
    }
}

fn apb(body: &str) -> Apb {
    match parse_body(body) {
        Ok(Sentence::Apb(a)) => a,
        other => panic!("expected an APB from {body}, got {other:?}"),
    }
}

fn bod(body: &str) -> Bod {
    match parse_body(body) {
        Ok(Sentence::Bod(b)) => b,
        other => panic!("expected a BOD from {body}, got {other:?}"),
    }
}

fn bwc(body: &str) -> Bwc {
    match parse_body(body) {
        Ok(Sentence::Bwc(b)) => b,
        other => panic!("expected a BWC from {body}, got {other:?}"),
    }
}

fn bwr(body: &str) -> Bwr {
    match parse_body(body) {
        Ok(Sentence::Bwr(b)) => b,
        other => panic!("expected a BWR from {body}, got {other:?}"),
    }
}

fn rmb(body: &str) -> Rmb {
    match parse_body(body) {
        Ok(Sentence::Rmb(r)) => r,
        other => panic!("expected an RMB from {body}, got {other:?}"),
    }
}

fn wpl(body: &str) -> Wpl {
    match parse_body(body) {
        Ok(Sentence::Wpl(w)) => w,
        other => panic!("expected a WPL from {body}, got {other:?}"),
    }
}

fn xte(body: &str) -> Xte {
    match parse_body(body) {
        Ok(Sentence::Xte(x)) => x,
        other => panic!("expected an XTE from {body}, got {other:?}"),
    }
}

fn wcv(body: &str) -> Wcv {
    match parse_body(body) {
        Ok(Sentence::Wcv(w)) => w,
        other => panic!("expected a WCV from {body}, got {other:?}"),
    }
}

fn ztg(body: &str) -> Ztg {
    match parse_body(body) {
        Ok(Sentence::Ztg(z)) => z,
        other => panic!("expected a ZTG from {body}, got {other:?}"),
    }
}

fn aam(body: &str) -> Aam {
    match parse_body(body) {
        Ok(Sentence::Aam(a)) => a,
        other => panic!("expected an AAM from {body}, got {other:?}"),
    }
}

fn id(text: &str) -> Option<WaypointId> {
    Some(WaypointId(text.to_string()))
}

fn assert_bearing(actual: Option<Bearing>, degrees: f64, reference: BearingReference, what: &str) {
    let bearing = actual.unwrap_or_else(|| panic!("{what} is absent"));
    assert_eq!(bearing.reference, reference, "{what} reference");
    assert_angle_deg(Some(bearing.angle), degrees, what);
}

const NM: f64 = 1852.0;

// Criterion 1: waypoint IDs.
#[test]
fn waypoint_ids() {
    assert_eq!(wpl(WPL).name, id("MARK1"));
    assert_eq!(
        wpl(WPL).name.as_ref().map(WaypointId::as_str),
        Some("MARK1")
    );
    assert_eq!(wpl(&body("ECWPL", &WPL_FIELDS, &[(4, "")])).name, None);
    // Kept as the sender wrote it: spaces, lower case and punctuation are not touched.
    for name in [
        "a b",
        "mark-1",
        "X",
        "0123456789012345678901234567890123456789",
    ] {
        assert_eq!(
            wpl(&body("ECWPL", &WPL_FIELDS, &[(4, name)])).name,
            id(name),
            "{name:?}"
        );
    }
    // A control character is rejected, with the field of the ID, in every sentence that has one.
    let bad = Err(ParseError::InvalidWaypointId(Field::WaypointId));
    assert_eq!(
        parse_body(&body("ECWPL", &WPL_FIELDS, &[(4, "A\u{1}B")])),
        bad
    );
    assert_eq!(
        parse_body(&body("ECAPB", &APB_FIELDS, &[(9, "\u{7f}")])),
        bad
    );
    assert_eq!(
        parse_body(&body("GPRMB", &RMB_FIELDS, &[(4, "\u{1f}")])),
        bad
    );
    assert_eq!(parse_body(&body("GPZTG", &ZTG_FIELDS, &[(2, "\t")])), bad);
    // The other sentences that carry an ID reject the same way, in each field that holds one.
    assert_eq!(
        parse_body(&body("ECBOD", &BOD_FIELDS, &[(4, "\u{1}")])),
        bad
    );
    assert_eq!(
        parse_body(&body("ECBOD", &BOD_FIELDS, &[(5, "\u{1}")])),
        bad
    );
    assert_eq!(
        parse_body(&body("GPBWC", &BWC_FIELDS, &[(11, "\u{1}")])),
        bad
    );
    assert_eq!(
        parse_body(&body("GPBWR", &BWC_FIELDS, &[(11, "\u{1}")])),
        bad
    );
    assert_eq!(
        parse_body(&body("GPRMB", &RMB_FIELDS, &[(3, "\u{1}")])),
        bad
    );
}

// Criterion 2: bearings and their references.
#[test]
fn bearing_references() {
    let a = apb(APB);
    let d = valid(&a.status);
    assert_bearing(
        d.bearing_origin_to_destination,
        87.5,
        BearingReference::True,
        "origin to destination",
    );
    // A magnetic bearing stays magnetic: nothing is converted.
    let a = apb(&body(
        "ECAPB",
        &APB_FIELDS,
        &[(8, "M"), (11, "M"), (13, "M")],
    ));
    let d = valid(&a.status);
    assert_bearing(
        d.bearing_origin_to_destination,
        87.5,
        BearingReference::Magnetic,
        "origin to destination",
    );
    assert_bearing(
        d.bearing_to_destination,
        90.0,
        BearingReference::Magnetic,
        "to destination",
    );
    assert_bearing(
        d.heading_to_steer,
        92.0,
        BearingReference::Magnetic,
        "heading to steer",
    );
    // A letter that is not T or M, or none next to a value, is an invalid indicator; none next to
    // no value is fine.
    for index in [8, 11, 13] {
        for bad in ["X", "", "TT"] {
            assert_eq!(
                parse_body(&body("ECAPB", &APB_FIELDS, &[(index, bad)])),
                Err(ParseError::InvalidIndicator(Field::BearingReference)),
                "field {index} {bad:?}"
            );
        }
    }
    assert!(parse_body(&body("ECAPB", &APB_FIELDS, &[(7, ""), (8, "")])).is_ok());
    // The angle rule: 360 is north, above it is out of range.
    let a = apb(&body("ECAPB", &APB_FIELDS, &[(7, "360.0")]));
    assert_bearing(
        valid(&a.status).bearing_origin_to_destination,
        0.0,
        BearingReference::True,
        "360",
    );
    assert_eq!(
        parse_body(&body("ECAPB", &APB_FIELDS, &[(7, "360.1")])),
        Err(ParseError::OutOfRange(Field::Bearing))
    );
    assert_eq!(
        parse_body(&body("ECAPB", &APB_FIELDS, &[(7, "-1.0")])),
        Err(ParseError::OutOfRange(Field::Bearing))
    );
    assert_eq!(
        parse_body(&body("ECAPB", &APB_FIELDS, &[(7, "x")])),
        Err(ParseError::InvalidNumber(Field::Bearing))
    );
    // BOD and BWC fix their letters: T then M.
    for (address, fields, true_letter, magnetic_letter) in [
        ("ECBOD", BOD_FIELDS.to_vec(), 1, 3),
        ("GPBWC", BWC_FIELDS.to_vec(), 6, 8),
        ("GPBWR", BWC_FIELDS.to_vec(), 6, 8),
    ] {
        for (index, bad) in [
            (true_letter, "M"),
            (true_letter, ""),
            (magnetic_letter, "T"),
            (magnetic_letter, ""),
        ] {
            assert_eq!(
                parse_body(&body(address, &fields, &[(index, bad)])),
                Err(ParseError::InvalidUnit(Field::Bearing)),
                "{address} field {index} {bad:?}"
            );
        }
    }
}

// Criterion 3: distances in nautical miles.
#[test]
fn nautical_mile_distances() {
    let b = bwc(BWC);
    assert_close(
        valid(&b.status).distance.expect("distance"),
        12.5 * NM,
        1e-9,
        "BWC distance",
    );
    assert_eq!(
        parse_body(&body("GPBWC", &BWC_FIELDS, &[(9, "-1.0")])),
        Err(ParseError::OutOfRange(Field::Distance))
    );
    for bad in ["K", "M", ""] {
        assert_eq!(
            parse_body(&body("GPBWC", &BWC_FIELDS, &[(10, bad)])),
            Err(ParseError::InvalidUnit(Field::Distance)),
            "{bad:?}"
        );
    }
    // An empty letter next to an empty distance is fine.
    assert!(parse_body(&body("GPBWC", &BWC_FIELDS, &[(9, ""), (10, "")])).is_ok());
    // The range of an RMB, the radius of an AAM and the cross-track error follow the same rule.
    let r = rmb(RMB);
    assert_close(
        valid(&r.status).range.expect("range"),
        2.5 * NM,
        1e-9,
        "RMB range",
    );
    assert_eq!(
        parse_body(&body("GPRMB", &RMB_FIELDS, &[(9, "-0.1")])),
        Err(ParseError::OutOfRange(Field::Range))
    );
    assert_close(
        aam(AAM).radius.expect("radius"),
        0.05 * NM,
        1e-9,
        "AAM radius",
    );
    assert_eq!(
        parse_body(&body("GPAAM", &AAM_FIELDS, &[(2, "-0.05")])),
        Err(ParseError::OutOfRange(Field::Radius))
    );
    assert_eq!(
        parse_body(&body("GPAAM", &AAM_FIELDS, &[(3, "")])),
        Err(ParseError::InvalidUnit(Field::Radius))
    );
}

// Criterion 4: cross-track error and the way to steer.
#[test]
fn cross_track_and_steer() {
    let x = xte(XTE);
    let cross = valid(&x.status).cross_track.expect("cross-track");
    assert_close(cross.distance, 0.15 * NM, 1e-9, "distance");
    assert_eq!(cross.steer, Some(Steer::Left));
    let x = xte(&body("GPXTE", &XTE_FIELDS, &[(3, "R")]));
    assert_eq!(
        valid(&x.status).cross_track.expect("cross-track").steer,
        Some(Steer::Right)
    );
    // A magnitude without a side is a magnitude and no side.
    let x = xte(&body("GPXTE", &XTE_FIELDS, &[(3, "")]));
    let cross = valid(&x.status).cross_track.expect("cross-track");
    assert_close(cross.distance, 0.15 * NM, 1e-9, "distance");
    assert_eq!(cross.steer, None);
    // A side without a magnitude is no cross-track error.
    let x = xte(&body("GPXTE", &XTE_FIELDS, &[(2, "")]));
    assert_eq!(valid(&x.status).cross_track, None);
    // A letter that is not L or R is an error, whether or not there is a magnitude.
    for edits in [vec![(3, "X")], vec![(2, ""), (3, "X")], vec![(3, "l")]] {
        assert_eq!(
            parse_body(&body("GPXTE", &XTE_FIELDS, &edits)),
            Err(ParseError::InvalidIndicator(Field::Steer)),
            "{edits:?}"
        );
    }
    // A negative magnitude is out of range; the unit is nautical miles.
    assert_eq!(
        parse_body(&body("GPXTE", &XTE_FIELDS, &[(2, "-0.15")])),
        Err(ParseError::OutOfRange(Field::CrossTrack))
    );
    assert_eq!(
        parse_body(&body("GPXTE", &XTE_FIELDS, &[(4, "K")])),
        Err(ParseError::InvalidUnit(Field::CrossTrack))
    );
    assert_eq!(
        parse_body(&body("GPXTE", &XTE_FIELDS, &[(4, "")])),
        Err(ParseError::InvalidUnit(Field::CrossTrack))
    );
    // The same in an RMB (fields 1 and 2) and an APB (fields 2, 3 and 4).
    let r = rmb(RMB);
    let cross = valid(&r.status).cross_track.expect("RMB cross-track");
    assert_close(cross.distance, 0.30 * NM, 1e-9, "RMB distance");
    assert_eq!(cross.steer, Some(Steer::Right));
    let a = apb(APB);
    let cross = valid(&a.status).cross_track.expect("APB cross-track");
    assert_close(cross.distance, 0.25 * NM, 1e-9, "APB distance");
    assert_eq!(cross.steer, Some(Steer::Left));
}

// Criterion 5: arrival flags.
#[test]
fn arrival_flags() {
    let a = aam(AAM);
    assert_eq!(a.arrival_circle_entered, Some(false));
    assert_eq!(a.perpendicular_passed, Some(false));
    let a = aam(&body("GPAAM", &AAM_FIELDS, &[(0, "A"), (1, "")]));
    assert_eq!(a.arrival_circle_entered, Some(true));
    assert_eq!(a.perpendicular_passed, None);
    for (address, fields, index) in [
        ("GPAAM", AAM_FIELDS.to_vec(), 0),
        ("GPAAM", AAM_FIELDS.to_vec(), 1),
        ("ECAPB", APB_FIELDS.to_vec(), 5),
        ("ECAPB", APB_FIELDS.to_vec(), 6),
        ("GPRMB", RMB_FIELDS.to_vec(), 12),
    ] {
        for bad in ["X", "a", "AV"] {
            assert_eq!(
                parse_body(&body(address, &fields, &[(index, bad)])),
                Err(ParseError::InvalidIndicator(Field::Arrival)),
                "{address} field {index} {bad:?}"
            );
        }
    }
}

// Criterion 6: the mode indicator voids a sentence that does not say the position is live.
#[test]
fn navigation_modes_void_or_keep() {
    type Mode = fn(&Sentence) -> Option<Option<PositionMode>>;
    // `None` is void, `Some(mode)` is a valid sentence with that mode.
    fn of<T>(
        status: &Validity<T>,
        mode: fn(&T) -> Option<PositionMode>,
    ) -> Option<Option<PositionMode>> {
        match status {
            Validity::Valid(data) => Some(mode(data)),
            Validity::Void => None,
        }
    }
    let cases: Vec<(&str, Vec<&str>, usize, Mode)> = vec![
        ("GPBWC", BWC_FIELDS.to_vec(), 12, |s| match s {
            Sentence::Bwc(b) => of(&b.status, |d| d.mode),
            other => panic!("{other:?}"),
        }),
        ("GPBWR", BWC_FIELDS.to_vec(), 12, |s| match s {
            Sentence::Bwr(b) => of(&b.status, |d| d.mode),
            other => panic!("{other:?}"),
        }),
        ("GPRMB", RMB_FIELDS.to_vec(), 13, |s| match s {
            Sentence::Rmb(r) => of(&r.status, |d| d.mode),
            other => panic!("{other:?}"),
        }),
        ("GPXTE", XTE_FIELDS.to_vec(), 5, |s| match s {
            Sentence::Xte(x) => of(&x.status, |d| d.mode),
            other => panic!("{other:?}"),
        }),
        ("GPWCV", WCV_FIELDS.to_vec(), 3, |s| match s {
            Sentence::Wcv(w) => of(&w.status, |d| d.mode),
            other => panic!("{other:?}"),
        }),
    ];
    for (address, fields, index, mode) in cases {
        let decode = |edits: &[(usize, &str)]| {
            mode(
                &parse_body(&body(address, &fields, edits))
                    .unwrap_or_else(|e| panic!("{address} {edits:?}: {e:?}")),
            )
        };
        for (letter, expected) in [
            ("A", PositionMode::Autonomous),
            ("D", PositionMode::Differential),
            ("F", PositionMode::RtkFloat),
            ("P", PositionMode::Precise),
            ("R", PositionMode::RtkInteger),
        ] {
            assert_eq!(
                decode(&[(index, letter)]),
                Some(Some(expected)),
                "{address} {letter}"
            );
        }
        // Empty: valid, no mode.
        assert_eq!(decode(&[(index, "")]), Some(None), "{address} empty");
        // Not a live mode: void.
        for letter in ["N", "E", "M", "S", "X", "AA"] {
            assert_eq!(decode(&[(index, letter)]), None, "{address} {letter}");
        }
        // Missing (a sentence from before NMEA 2.3): valid, no mode.
        let short = format!("{address},{}", fields[..index].join(","));
        let sentence = parse_body(&short).unwrap_or_else(|e| panic!("{short}: {e:?}"));
        assert_eq!(mode(&sentence), Some(None), "{address} without the field");
    }
}

// Criterion 7: closing velocity.
#[test]
fn closing_velocity_may_be_negative() {
    let knot = 1852.0 / 3600.0;
    let r = rmb(RMB);
    assert_close(
        valid(&r.status).closing_velocity.expect("velocity"),
        3.2 * knot,
        1e-9,
        "RMB velocity",
    );
    let r = rmb(&body("GPRMB", &RMB_FIELDS, &[(11, "-3.2")]));
    assert_close(
        valid(&r.status).closing_velocity.expect("velocity"),
        -3.2 * knot,
        1e-9,
        "RMB moving away",
    );
    let w = wcv(&body("GPWCV", &WCV_FIELDS, &[(0, "-4.2")]));
    assert_close(
        valid(&w.status).closing_velocity.expect("velocity"),
        -4.2 * knot,
        1e-9,
        "WCV moving away",
    );
    // No limit of its own (Decision 7), and no sign trickery on zero.
    let w = wcv(&body("GPWCV", &WCV_FIELDS, &[(0, "99999.9")]));
    assert!(valid(&w.status).closing_velocity.expect("velocity") > 40_000.0);
    let w = wcv(&body("GPWCV", &WCV_FIELDS, &[(0, "-0.0")]));
    let v = valid(&w.status).closing_velocity.expect("velocity");
    assert!(v == 0.0 && v.is_sign_positive(), "negative zero is zero");
    for bad in ["x", "1e3", "nan", "inf"] {
        assert_eq!(
            parse_body(&body("GPWCV", &WCV_FIELDS, &[(0, bad)])),
            Err(ParseError::InvalidNumber(Field::ClosingVelocity)),
            "{bad:?}"
        );
    }
    assert_eq!(
        parse_body(&body("GPWCV", &WCV_FIELDS, &[(1, "K")])),
        Err(ParseError::InvalidUnit(Field::ClosingVelocity))
    );
}

// Criterion 8: APB.
#[test]
fn apb_example_and_voids() {
    let a = apb(APB);
    assert_eq!(a.talker.as_str(), "EC");
    let d = valid(&a.status);
    let cross = d.cross_track.expect("cross-track");
    assert_close(cross.distance, 463.0, 1e-9, "distance");
    assert_eq!(cross.steer, Some(Steer::Left));
    assert_eq!(d.arrival_circle_entered, Some(false));
    assert_eq!(d.perpendicular_passed, Some(false));
    assert_bearing(
        d.bearing_origin_to_destination,
        87.5,
        BearingReference::True,
        "origin to destination",
    );
    assert_eq!(d.destination, id("MARK1"));
    assert_bearing(
        d.bearing_to_destination,
        90.0,
        BearingReference::True,
        "to destination",
    );
    assert_bearing(
        d.heading_to_steer,
        92.0,
        BearingReference::True,
        "heading to steer",
    );
    // Field 1 must be `A`; field 2 `V` voids; field 2 empty or `A` does not.
    for status in ["V", "", "X", "a"] {
        assert_eq!(
            apb(&body("ECAPB", &APB_FIELDS, &[(0, status)])).status,
            Validity::Void,
            "status {status:?}"
        );
    }
    // Field 2 is live only when it is `A` or empty: `V` and anything else the standard does not
    // define voids, as for field 1 (SPEC-0013 Decision 3).
    for status in ["V", "X", "v", "a", "AA", "1"] {
        assert_eq!(
            apb(&body("ECAPB", &APB_FIELDS, &[(1, status)])).status,
            Validity::Void,
            "second status {status:?}"
        );
    }
    for status in ["", "A"] {
        assert!(
            matches!(
                apb(&body("ECAPB", &APB_FIELDS, &[(1, status)])).status,
                Validity::Valid(_)
            ),
            "second status {status:?}"
        );
    }
    // A void APB carries nothing, whatever its fields say, and its other fields are not read.
    assert_eq!(
        apb(&body("ECAPB", &APB_FIELDS, &[(0, "V"), (7, "999.9")])).status,
        Validity::Void
    );
    // An APB has 14 fields, or 15 with a mode.
    for count in [13, 16] {
        let mut fields = APB_FIELDS.to_vec();
        fields.resize(count, "");
        assert_eq!(
            parse_body(&format!("ECAPB,{}", fields.join(","))),
            Err(ParseError::FieldCount { found: count })
        );
    }
}

// Criterion 9: BOD.
#[test]
fn bod_example_and_origin() {
    let b = bod(BOD);
    assert_eq!(b.talker.as_str(), "EC");
    assert_angle_deg(b.bearing_true, 85.0, "true");
    assert_angle_deg(b.bearing_magnetic, 92.5, "magnetic");
    assert_eq!(b.destination, id("MARK2"));
    assert_eq!(b.origin, id("MARK1"));
    // A plain GOTO has no origin: five fields, or six with the last empty.
    let five = bod("ECBOD,085.0,T,092.5,M,MARK2");
    assert_eq!(five.destination, id("MARK2"));
    assert_eq!(five.origin, None);
    assert_eq!(bod(&body("ECBOD", &BOD_FIELDS, &[(5, "")])).origin, None);
}

// Criterion 10: BWC and BWR.
#[test]
fn bwc_and_bwr_examples() {
    let b = bwc(BWC);
    let d = valid(&b.status);
    assert_eq!(
        d.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_position(d.position, 48.0 + 7.04 / 60.0, -(122.0 + 17.34 / 60.0));
    assert_angle_deg(d.bearing_true, 45.0, "true");
    assert_angle_deg(d.bearing_magnetic, 52.0, "magnetic");
    assert_close(d.distance.expect("distance"), 23_150.0, 1e-9, "distance");
    assert_eq!(d.waypoint, id("MARK3"));
    assert_eq!(d.mode, Some(PositionMode::Autonomous));
    // The same fields under BWR give a BWR, which is a different sentence.
    let r = bwr(BWR);
    assert_eq!(valid(&r.status), d);
    assert_eq!(
        parse_body(BWC).map(|s| s.sentence_type().to_string()),
        Ok("BWC".into())
    );
    assert_eq!(
        parse_body(BWR).map(|s| s.sentence_type().to_string()),
        Ok("BWR".into())
    );
    // Twelve fields (no mode) are fine; a mode of `S` voids.
    let twelve = bwc(&format!("GPBWC,{}", BWC_FIELDS[..12].join(",")));
    assert_eq!(valid(&twelve.status).mode, None);
    assert_eq!(
        bwc(&body("GPBWC", &BWC_FIELDS, &[(12, "S")])).status,
        Validity::Void
    );
    assert_eq!(
        bwr(&body("GPBWR", &BWC_FIELDS, &[(12, "S")])).status,
        Validity::Void
    );
    // Bad time, hemisphere and coordinates are rejected as in every sentence with a position.
    assert_eq!(
        parse_body(&body("GPBWC", &BWC_FIELDS, &[(0, "126019")])),
        Err(ParseError::InvalidTime)
    );
    assert_eq!(
        parse_body(&body("GPBWC", &BWC_FIELDS, &[(2, "X")])),
        Err(ParseError::InvalidHemisphere(Field::Latitude))
    );
    assert_eq!(
        parse_body(&body("GPBWR", &BWC_FIELDS, &[(4, "")])),
        Err(ParseError::InvalidHemisphere(Field::Longitude))
    );
}

// Criterion 11: RMB.
#[test]
fn rmb_example_and_voids() {
    let r = rmb(RMB);
    assert_eq!(r.talker.as_str(), "GP");
    let d = valid(&r.status);
    let cross = d.cross_track.expect("cross-track");
    assert_close(cross.distance, 555.6, 1e-9, "distance");
    assert_eq!(cross.steer, Some(Steer::Right));
    assert_eq!(d.origin, id("MARK1"));
    assert_eq!(d.destination, id("MARK2"));
    assert_position(
        d.destination_position,
        48.0 + 7.04 / 60.0,
        -(122.0 + 17.34 / 60.0),
    );
    assert_close(d.range.expect("range"), 4630.0, 1e-9, "range");
    assert_angle_deg(d.bearing, 75.0, "bearing");
    assert_close(
        d.closing_velocity.expect("velocity"),
        3.2 * 1852.0 / 3600.0,
        1e-9,
        "velocity",
    );
    assert_eq!(d.arrival, Some(false));
    assert_eq!(d.mode, Some(PositionMode::Autonomous));
    for status in ["V", "", "X"] {
        assert_eq!(
            rmb(&body("GPRMB", &RMB_FIELDS, &[(0, status)])).status,
            Validity::Void,
            "status {status:?}"
        );
    }
    // No upper limit on the range (Decision 7).
    let r = rmb(&body("GPRMB", &RMB_FIELDS, &[(9, "99999.9")]));
    assert!(valid(&r.status).range.expect("range") > 1.8e8);
    // Thirteen fields (no mode) decode.
    let thirteen = rmb(&format!("GPRMB,{}", RMB_FIELDS[..13].join(",")));
    assert_eq!(valid(&thirteen.status).mode, None);
}

// Criterion 12: WPL.
#[test]
fn wpl_example() {
    let w = wpl(WPL);
    assert_eq!(w.talker.as_str(), "EC");
    assert_position(w.position, 48.0 + 7.04 / 60.0, -(122.0 + 17.34 / 60.0));
    assert_eq!(w.name, id("MARK1"));
    // No status: all fields empty still decodes, to nothing.
    let empty = wpl("ECWPL,,,,,");
    assert_eq!((empty.position, empty.name), (None, None));
    assert_eq!(
        parse_body(&body("ECWPL", &WPL_FIELDS, &[(1, "X")])),
        Err(ParseError::InvalidHemisphere(Field::Latitude))
    );
    assert_eq!(
        parse_body(&body("ECWPL", &WPL_FIELDS, &[(3, "")])),
        Err(ParseError::InvalidHemisphere(Field::Longitude))
    );
}

// Criterion 13: XTE.
#[test]
fn xte_example_and_void() {
    let x = xte(XTE);
    let d = valid(&x.status);
    assert_close(
        d.cross_track.expect("cross-track").distance,
        277.8,
        1e-9,
        "distance",
    );
    assert_eq!(d.mode, Some(PositionMode::Autonomous));
    assert_eq!(xte("GPXTE,V,V,,,N,S").status, Validity::Void);
    assert_eq!(xte("GPXTE,V,A,0.15,L,N,A").status, Validity::Void);
    assert_eq!(xte("GPXTE,A,V,0.15,L,N,A").status, Validity::Void);
    for status in ["X", "v", "a", "AA", "1"] {
        assert_eq!(
            xte(&format!("GPXTE,A,{status},0.15,L,N,A")).status,
            Validity::Void,
            "second status {status:?}"
        );
    }
    assert!(matches!(
        xte("GPXTE,A,A,0.15,L,N,A").status,
        Validity::Valid(_)
    ));
    assert!(matches!(
        xte("GPXTE,A,,0.15,L,N,A").status,
        Validity::Valid(_)
    ));
    // A mode that is not live voids, and five fields (no mode) decode.
    assert_eq!(
        xte(&body("GPXTE", &XTE_FIELDS, &[(5, "S")])).status,
        Validity::Void
    );
    assert!(matches!(
        xte("GPXTE,A,A,0.15,L,N").status,
        Validity::Valid(_)
    ));
}

// Criterion 17: a sentence with every field empty decodes, to nothing: absent, or void for the
// sentences that carry a status.
#[test]
fn a_sentence_with_every_field_empty_decodes() {
    for (address, fields) in [
        ("ECAPB", 14),
        ("ECBOD", 6),
        ("ECBOD", 5),
        ("GPBWC", 13),
        ("GPBWC", 12),
        ("GPBWR", 13),
        ("GPBWR", 12),
        ("GPRMB", 14),
        ("GPRMB", 13),
        ("ECWPL", 5),
        ("GPXTE", 6),
        ("GPXTE", 5),
        ("GPWCV", 4),
        ("GPWCV", 3),
        ("GPZTG", 3),
        ("GPAAM", 5),
        ("IIBWW", 6),
        ("GPWNC", 6),
        ("IIVDR", 6),
        ("GPR00", 1),
        ("HCXDR", 4),
        ("HCXDR", 8),
        ("GPALR", 5),
        ("GPACK", 1),
        ("CDDSC", 11),
    ] {
        let empty = format!("{address},{}", vec![""; fields].join(","));
        assert!(
            parse_body(&empty).is_ok(),
            "{address} with {fields} empty fields: {:?}",
            parse_body(&empty)
        );
    }
}

// Criterion 14: WCV.
#[test]
fn wcv_example() {
    let w = wcv(WCV);
    let d = valid(&w.status);
    assert_close(
        d.closing_velocity.expect("velocity"),
        4.2 * 1852.0 / 3600.0,
        1e-9,
        "velocity",
    );
    assert_eq!(d.waypoint, id("MARK2"));
    assert_eq!(d.mode, Some(PositionMode::Autonomous));
    // Three fields, or an empty mode: accepted (Decision 3).
    let three = wcv("GPWCV,4.2,N,MARK2");
    assert_eq!(valid(&three.status).mode, None);
    let empty = wcv("GPWCV,4.2,N,MARK2,");
    assert_eq!(valid(&empty.status).mode, None);
    assert_eq!(
        wcv(&body("GPWCV", &WCV_FIELDS, &[(3, "N")])).status,
        Validity::Void
    );
}

// Criterion 15: ZTG.
#[test]
fn ztg_example_and_limits() {
    let z = ztg(ZTG);
    assert_eq!(
        z.time,
        Some(UtcTime {
            hour: 12,
            minute: 35,
            second: 19.0
        })
    );
    assert_close(
        z.time_remaining.expect("remaining"),
        6330.0,
        1e-9,
        "remaining",
    );
    assert_eq!(z.destination, id("MARK2"));
    let remaining = |text: &str| ztg(&body("GPZTG", &ZTG_FIELDS, &[(1, text)])).time_remaining;
    assert_close(
        remaining("014530.50").expect("fraction"),
        6330.5,
        1e-9,
        "fraction",
    );
    assert_close(remaining("000000").expect("zero"), 0.0, 1e-12, "zero");
    // `hh` may be as large as 99: a three-day passage is a real time remaining (Decision 6).
    assert_close(
        remaining("995959").expect("largest"),
        99.0 * 3600.0 + 59.0 * 60.0 + 59.0,
        1e-9,
        "largest",
    );
    assert_close(
        remaining("720000").expect("three days"),
        259_200.0,
        1e-9,
        "three days",
    );
    for bad in [
        // Five digits and 4-digit forms are not `hhmmss`; seconds out of range in a seven-digit one.
        "14530",
        "01453",
        "01453.5",
        "0145301.5",
        "996059",
        "995960",
        "1530",
        "0145300",
        "01453a",
        "014530.",
        "-14530",
        "01 530",
        "014530.5x",
        "99:59:59",
    ] {
        assert_eq!(
            parse_body(&body("GPZTG", &ZTG_FIELDS, &[(1, bad)])),
            Err(ParseError::InvalidDuration),
            "{bad:?}"
        );
    }
    assert_eq!(
        parse_body(&body("GPZTG", &ZTG_FIELDS, &[(0, "246019")])),
        Err(ParseError::InvalidTime)
    );
}

// Criterion 16: AAM.
#[test]
fn aam_example() {
    let a = aam(AAM);
    assert_eq!(a.arrival_circle_entered, Some(false));
    assert_eq!(a.perpendicular_passed, Some(false));
    assert_close(a.radius.expect("radius"), 92.6, 1e-9, "radius");
    assert_eq!(a.waypoint, id("MARK1"));
    // No status: the flags say what they say, and the sentence is never void.
    let a = aam(&body("GPAAM", &AAM_FIELDS, &[(0, "A"), (1, "A")]));
    assert_eq!(
        (a.arrival_circle_entered, a.perpendicular_passed),
        (Some(true), Some(true))
    );
}

// --- SPEC-0012 (group 5: MDA, MTA, VWT) -------------------------------------------------------

/// One inch of mercury in pascal (SPEC-0012 Scope).
const INCH_OF_MERCURY: f64 = 3386.389;

fn mda(body: &str) -> Mda {
    match parse_body(body) {
        Ok(Sentence::Mda(m)) => m,
        other => panic!("expected an MDA from {body}, got {other:?}"),
    }
}

fn mda_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("WIMDA", &MDA_FIELDS, edits))
}

fn mda_ok(edits: &[(usize, &str)]) -> Mda {
    mda(&body("WIMDA", &MDA_FIELDS, edits))
}

fn mta(body: &str) -> Mta {
    match parse_body(body) {
        Ok(Sentence::Mta(m)) => m,
        other => panic!("expected an MTA from {body}, got {other:?}"),
    }
}

fn vwt(body: &str) -> Vwt {
    match parse_body(body) {
        Ok(Sentence::Vwt(v)) => v,
        other => panic!("expected a VWT from {body}, got {other:?}"),
    }
}

fn vwt_with(edits: &[(usize, &str)]) -> Result<Sentence, ParseError> {
    parse_body(&body("IIVWT", &VWT_FIELDS, edits))
}

// MDA: criterion 1
#[test]
fn mda_example() {
    let m = mda(MDA);
    assert_eq!(m.talker.as_str(), "WI");
    // The inches of mercury come first.
    assert_close(
        m.pressure.expect("pressure"),
        29.92 * INCH_OF_MERCURY,
        1e-6,
        "pressure",
    );
    assert_close(m.air_temperature.expect("air"), 294.65, 1e-9, "air");
    assert_close(m.water_temperature.expect("water"), 291.35, 1e-9, "water");
    assert_close(
        m.relative_humidity.expect("humidity"),
        0.65,
        1e-12,
        "humidity",
    );
    assert_close(m.dew_point.expect("dew point"), 287.45, 1e-9, "dew point");
    assert_angle_deg(m.wind_direction_true, 270.0, "true");
    assert_angle_deg(m.wind_direction_magnetic, 265.0, "magnetic");
    // The knots come first.
    assert_close(m.wind_speed.expect("speed"), 12.0 * KNOT, 1e-9, "speed");
}

// MDA: criterion 2
#[test]
fn mda_pressure_units() {
    // Inches of mercury alone, bars alone.
    let m = mda_ok(&[(2, ""), (3, "")]);
    assert_close(
        m.pressure.expect("inHg"),
        29.92 * INCH_OF_MERCURY,
        1e-6,
        "inHg",
    );
    let m = mda_ok(&[(0, ""), (1, "")]);
    assert_close(m.pressure.expect("bar"), 101_300.0, 1e-6, "bar");
    // Neither: absent, whatever the letters say.
    assert_eq!(mda_ok(&[(0, ""), (2, "")]).pressure, None);
    // Two pressures agree within what their printed precision allows, and no further.
    assert!(mda_with(&[(2, "1.0133")]).is_ok(), "9 Pa apart");
    assert_eq!(
        mda_with(&[(2, "1.0135")]),
        Err(ParseError::InconsistentPressure),
        "29 Pa apart, 0.0001 bar and 0.01 inHg"
    );
    assert_eq!(
        mda_with(&[(2, "1.100")]),
        Err(ParseError::InconsistentPressure)
    );
    assert_eq!(
        mda_with(&[(0, "10.00")]),
        Err(ParseError::InconsistentPressure)
    );
    // Negative, malformed; zero is a pressure; no upper bound.
    for index in [0, 2] {
        assert_eq!(
            mda_with(&[(index, "-0.01")]),
            Err(ParseError::OutOfRange(Field::Pressure)),
            "field {index}"
        );
        assert_eq!(
            mda_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(Field::Pressure)),
            "field {index}"
        );
    }
    let m = mda_ok(&[(0, "0.00"), (2, "0.000")]);
    assert_eq!(m.pressure, Some(0.0));
    let m = mda_ok(&[(0, ""), (1, ""), (2, "2.000")]);
    assert_close(m.pressure.expect("2 bar"), 200_000.0, 1e-6, "2 bar");
}

// MDA: criterion 3
#[test]
fn mda_unit_letters() {
    let letters = [
        (1, Field::Pressure),
        (3, Field::Pressure),
        (5, Field::Temperature),
        (7, Field::Temperature),
        (11, Field::Temperature),
        (13, Field::WindDirection),
        (15, Field::MagneticWindDirection),
        (17, Field::WindSpeed),
        (19, Field::WindSpeed),
    ];
    for (index, field) in letters {
        for bad in ["X", "c", "CC", ""] {
            assert_eq!(
                mda_with(&[(index, bad)]),
                Err(ParseError::InvalidUnit(field)),
                "field {index} letter {bad:?}"
            );
        }
    }
    // An empty letter next to an empty value is fine; a wrong letter is not, even next to none.
    assert!(mda_with(&[(0, ""), (1, ""), (2, ""), (3, "")]).is_ok());
    assert_eq!(
        mda_with(&[(4, ""), (5, "F")]),
        Err(ParseError::InvalidUnit(Field::Temperature))
    );
}

// MDA: criterion 4
#[test]
fn mda_temperatures() {
    // Index, and the value that field fills.
    type Value = fn(&Mda) -> Option<f64>;
    let pick: [(usize, Value); 3] = [
        (4, |m| m.air_temperature),
        (6, |m| m.water_temperature),
        (10, |m| m.dew_point),
    ];
    for (index, value) in pick {
        assert_close(
            value(&mda_ok(&[(index, "-273.15")])).expect("absolute zero"),
            0.0,
            1e-9,
            "0 K",
        );
        assert_eq!(
            mda_with(&[(index, "-273.16")]),
            Err(ParseError::OutOfRange(Field::Temperature)),
            "field {index}"
        );
        assert_eq!(
            mda_with(&[(index, "abc")]),
            Err(ParseError::InvalidNumber(Field::Temperature)),
            "field {index}"
        );
    }
    // Each is read on its own.
    assert_eq!(mda_ok(&[(4, "")]).air_temperature, None);
    assert!(mda_ok(&[(4, "")]).water_temperature.is_some());
    assert_eq!(mda_ok(&[(6, "")]).water_temperature, None);
    assert!(mda_ok(&[(6, "")]).dew_point.is_some());
    assert_eq!(mda_ok(&[(10, "")]).dew_point, None);
    assert!(mda_ok(&[(10, "")]).air_temperature.is_some());
}

// MDA: criterion 5
#[test]
fn mda_humidity() {
    assert_eq!(mda_ok(&[(8, "0.0")]).relative_humidity, Some(0.0));
    assert_eq!(mda_ok(&[(8, "100.0")]).relative_humidity, Some(1.0));
    assert_eq!(mda_ok(&[(8, "")]).relative_humidity, None);
    for bad in ["100.1", "-0.1"] {
        assert_eq!(
            mda_with(&[(8, bad)]),
            Err(ParseError::OutOfRange(Field::Humidity)),
            "humidity {bad:?}"
        );
    }
    assert_eq!(
        mda_with(&[(8, "abc")]),
        Err(ParseError::InvalidNumber(Field::Humidity))
    );
    // The absolute humidity is a number or empty (its value: `mda_absolute_humidity`).
    assert_eq!(
        mda_with(&[(9, "abc")]),
        Err(ParseError::InvalidNumber(Field::Humidity))
    );
}

// MDA: criterion 6
#[test]
fn mda_wind() {
    assert_angle_deg(
        mda_ok(&[(12, "360.0")]).wind_direction_true,
        0.0,
        "360 true",
    );
    assert_angle_deg(
        mda_ok(&[(14, "360.0")]).wind_direction_magnetic,
        0.0,
        "360 magnetic",
    );
    assert_eq!(
        mda_with(&[(12, "360.1")]),
        Err(ParseError::OutOfRange(Field::WindDirection))
    );
    assert_eq!(
        mda_with(&[(14, "-0.1")]),
        Err(ParseError::OutOfRange(Field::MagneticWindDirection))
    );
    assert_eq!(mda_ok(&[(12, "")]).wind_direction_true, None);
    assert!(mda_ok(&[(12, "")]).wind_direction_magnetic.is_some());
    // Speed: knots first, then m/s; they must agree within their printed precision.
    let m = mda_ok(&[(16, "")]);
    assert_close(m.wind_speed.expect("m/s"), 6.2, 1e-12, "m/s");
    let m = mda_ok(&[(18, "")]);
    assert_close(m.wind_speed.expect("knots"), 12.0 * KNOT, 1e-9, "knots");
    assert_eq!(mda_ok(&[(16, ""), (18, "")]).wind_speed, None);
    assert_eq!(
        mda_with(&[(16, "30.0")]),
        Err(ParseError::InconsistentSpeed)
    );
    for index in [16, 18] {
        assert_eq!(
            mda_with(&[(index, "-1.0")]),
            Err(ParseError::OutOfRange(Field::WindSpeed)),
            "field {index}"
        );
    }
}

// MTA: criterion 7
#[test]
fn mta_example_and_rules() {
    let m = mta(MTA);
    assert_eq!(m.talker.as_str(), "WI");
    assert_close(m.temperature.expect("temperature"), 294.65, 1e-9, "kelvin");
    let with = |edits: &[(usize, &str)]| parse_body(&body("WIMTA", &MTA_FIELDS, edits));
    for bad in ["F", "", "c", "CC"] {
        assert_eq!(
            with(&[(1, bad)]),
            Err(ParseError::InvalidUnit(Field::Temperature)),
            "unit {bad:?}"
        );
    }
    assert_close(
        mta(&body("WIMTA", &MTA_FIELDS, &[(0, "-273.15")]))
            .temperature
            .expect("zero"),
        0.0,
        1e-9,
        "0 K",
    );
    assert_eq!(
        with(&[(0, "-273.16")]),
        Err(ParseError::OutOfRange(Field::Temperature))
    );
    assert_eq!(
        with(&[(0, "abc")]),
        Err(ParseError::InvalidNumber(Field::Temperature))
    );
    // Empty is absent, with or without its letter.
    for letter in ["C", ""] {
        assert_eq!(
            mta(&body("WIMTA", &MTA_FIELDS, &[(0, ""), (1, letter)])).temperature,
            None
        );
    }
}

// VWT: criterion 8
#[test]
fn vwt_example() {
    let v = vwt(VWT);
    assert_eq!(v.talker.as_str(), "II");
    assert_angle_deg(v.angle, 75.0, "starboard");
    // Knots first.
    assert_close(v.speed.expect("speed"), KNOT, 1e-9, "speed");
}

#[test]
fn vwt_angle_sides() {
    assert_angle_deg(
        vwt(&body("IIVWT", &VWT_FIELDS, &[(1, "L")])).angle,
        -75.0,
        "port",
    );
    for side in ["L", "R"] {
        let v = vwt(&body("IIVWT", &VWT_FIELDS, &[(0, "180.0"), (1, side)]));
        assert_close(
            v.angle.expect("angle").radians(),
            std::f64::consts::PI,
            1e-12,
            side,
        );
        let v = vwt(&body("IIVWT", &VWT_FIELDS, &[(0, "0.0"), (1, side)]));
        let zero = v.angle.expect("angle").radians();
        assert!(zero == 0.0 && zero.is_sign_positive(), "zero on {side}");
    }
    for bad in ["180.1", "-1.0"] {
        assert_eq!(
            vwt_with(&[(0, bad)]),
            Err(ParseError::OutOfRange(Field::WindAngle)),
            "angle {bad:?}"
        );
    }
    assert_eq!(
        vwt_with(&[(0, "abc")]),
        Err(ParseError::InvalidNumber(Field::WindAngle))
    );
    for bad in ["", "X", "l", "LR"] {
        assert_eq!(
            vwt_with(&[(1, bad)]),
            Err(ParseError::InvalidHemisphere(Field::WindAngle)),
            "letter {bad:?}"
        );
    }
    // An empty value is absent whatever the letter says.
    for letter in ["", "X", "L"] {
        assert_eq!(
            vwt(&body("IIVWT", &VWT_FIELDS, &[(0, ""), (1, letter)])).angle,
            None
        );
    }
}

// VWT: criterion 9
#[test]
fn vwt_speed_units() {
    let v = vwt(&body("IIVWT", &VWT_FIELDS, &[(2, "")]));
    assert_close(v.speed.expect("m/s"), 0.51, 1e-12, "m/s");
    let v = vwt(&body("IIVWT", &VWT_FIELDS, &[(2, ""), (4, "")]));
    assert_close(v.speed.expect("km/h"), 1.85 / 3.6, 1e-12, "km/h");
    for (index, bad) in [(3, "M"), (3, ""), (5, "N"), (5, ""), (7, "M"), (7, "")] {
        assert_eq!(
            vwt_with(&[(index, bad)]),
            Err(ParseError::InvalidUnit(Field::WindSpeed)),
            "field {index} letter {bad:?}"
        );
    }
    for index in [2, 4, 6] {
        assert_eq!(
            vwt_with(&[(index, "-1.0")]),
            Err(ParseError::OutOfRange(Field::WindSpeed)),
            "field {index}"
        );
    }
    assert_eq!(vwt_with(&[(2, "30.0")]), Err(ParseError::InconsistentSpeed));
    assert_eq!(vwt_with(&[(6, "50.0")]), Err(ParseError::InconsistentSpeed));
    // The rule is "no more than": two readings that differ by exactly their combined printed
    // precision agree (1.2 m/s and 5 km/h are 0.0500 + 0.1389 m/s apart), and a hair more does not.
    for (m_s, km_h) in [("1.2", "5"), ("1.3", "4")] {
        assert!(
            vwt_with(&[(2, ""), (4, m_s), (6, km_h)]).is_ok(),
            "{m_s} m/s with {km_h} km/h"
        );
    }
    assert_eq!(
        vwt_with(&[(2, ""), (4, "1.2"), (6, "5.5")]),
        Err(ParseError::InconsistentSpeed)
    );
}

// --- SPEC-0015 (group 7: BWW, WNC, VDR) -------------------------------------------------------

fn bww(body: &str) -> Bww {
    match parse_body(body) {
        Ok(Sentence::Bww(b)) => b,
        other => panic!("expected a BWW from {body}, got {other:?}"),
    }
}

fn wnc(body: &str) -> Wnc {
    match parse_body(body) {
        Ok(Sentence::Wnc(w)) => w,
        other => panic!("expected a WNC from {body}, got {other:?}"),
    }
}

fn vdr(body: &str) -> Vdr {
    match parse_body(body) {
        Ok(Sentence::Vdr(v)) => v,
        other => panic!("expected a VDR from {body}, got {other:?}"),
    }
}

// Criterion 1: BWW.
#[test]
fn bww_example_and_units() {
    let b = bww(BWW);
    assert_eq!(b.talker.as_str(), "II");
    assert_angle_deg(b.bearing_true, 85.0, "true");
    assert_angle_deg(b.bearing_magnetic, 92.5, "magnetic");
    assert_eq!(b.destination, id("MARK2"));
    assert_eq!(b.origin, id("MARK1"));

    // Each field may be empty, and only that one is absent.
    assert_eq!(
        bww(&body("IIBWW", &BWW_FIELDS, &[(0, "")])).bearing_true,
        None
    );
    assert_eq!(
        bww(&body("IIBWW", &BWW_FIELDS, &[(2, "")])).bearing_magnetic,
        None
    );
    assert_eq!(
        bww(&body("IIBWW", &BWW_FIELDS, &[(4, "")])).destination,
        None
    );
    assert_eq!(bww(&body("IIBWW", &BWW_FIELDS, &[(5, "")])).origin, None);
    assert_eq!(
        bww(&body("IIBWW", &BWW_FIELDS, &[(5, "")])).destination,
        id("MARK2")
    );

    // 360 is north.
    assert_angle_deg(
        bww(&body("IIBWW", &BWW_FIELDS, &[(0, "360.0")])).bearing_true,
        0.0,
        "360",
    );
    // The letters are fixed, and a value needs its letter.
    for (index, letter) in [(1, "M"), (3, "T"), (1, ""), (3, ""), (1, "X")] {
        assert_eq!(
            parse_body(&body("IIBWW", &BWW_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(Field::Bearing)),
            "letter {letter:?} at {index}"
        );
    }
    for bad in ["361.0", "-1.0"] {
        assert_eq!(
            parse_body(&body("IIBWW", &BWW_FIELDS, &[(0, bad)])),
            Err(ParseError::OutOfRange(Field::Bearing)),
            "{bad}"
        );
    }
}

// Criterion 2: WNC.
#[test]
fn wnc_example_units_and_agreement() {
    let w = wnc(WNC);
    assert_eq!(w.talker.as_str(), "GP");
    assert_close(
        w.distance.expect("distance"),
        6.8 * 1852.0,
        1e-6,
        "distance",
    );
    assert_eq!(w.destination, id("MARK2"));
    assert_eq!(w.origin, id("MARK1"));

    // Either unit alone is enough.
    let nm_only = wnc(&body("GPWNC", &WNC_FIELDS, &[(2, "")]));
    assert_close(nm_only.distance.expect("nm"), 12_593.6, 1e-6, "nm only");
    let km_only = wnc(&body("GPWNC", &WNC_FIELDS, &[(0, "")]));
    assert_close(km_only.distance.expect("km"), 12_600.0, 1e-6, "km only");
    let neither = wnc(&body("GPWNC", &WNC_FIELDS, &[(0, ""), (2, "")]));
    assert_eq!(neither.distance, None);

    // Within the printed precision of both (half of 0.1 nm and half of 0.1 km): 106.4 m apart.
    let close = wnc(&body("GPWNC", &WNC_FIELDS, &[(2, "12.7")]));
    assert_close(
        close.distance.expect("first present"),
        12_593.6,
        1e-6,
        "nm first",
    );
    // Beyond it: 206.4 m apart.
    assert_eq!(
        parse_body(&body("GPWNC", &WNC_FIELDS, &[(2, "12.8")])),
        Err(ParseError::InconsistentDistance)
    );

    for (index, letter) in [(1, "K"), (3, "N"), (1, ""), (3, ""), (1, "X")] {
        assert_eq!(
            parse_body(&body("GPWNC", &WNC_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(Field::Distance)),
            "letter {letter:?} at {index}"
        );
    }
    for index in [0, 2] {
        assert_eq!(
            parse_body(&body("GPWNC", &WNC_FIELDS, &[(index, "-1.0")])),
            Err(ParseError::OutOfRange(Field::Distance)),
            "negative at {index}"
        );
    }
    assert_eq!(
        wnc(&body("GPWNC", &WNC_FIELDS, &[(4, "")])).destination,
        None
    );
    assert_eq!(wnc(&body("GPWNC", &WNC_FIELDS, &[(5, "")])).origin, None);
}

// Criterion 3: VDR.
#[test]
fn vdr_example_and_units() {
    let v = vdr(VDR);
    assert_eq!(v.talker.as_str(), "II");
    assert_angle_deg(v.set_true, 270.0, "set true");
    assert_angle_deg(v.set_magnetic, 265.0, "set magnetic");
    assert_close(
        v.drift.expect("drift"),
        1.2 * 1852.0 / 3600.0,
        1e-9,
        "drift",
    );

    assert_eq!(vdr(&body("IIVDR", &VDR_FIELDS, &[(0, "")])).set_true, None);
    assert_eq!(
        vdr(&body("IIVDR", &VDR_FIELDS, &[(2, "")])).set_magnetic,
        None
    );
    assert_eq!(vdr(&body("IIVDR", &VDR_FIELDS, &[(4, "")])).drift, None);
    assert_eq!(
        vdr(&body("IIVDR", &VDR_FIELDS, &[(4, "0")])).drift,
        Some(0.0)
    );

    for (index, letter, field) in [
        (1, "M", Field::Set),
        (3, "T", Field::Set),
        (1, "", Field::Set),
        (5, "K", Field::Drift),
        (5, "", Field::Drift),
        (5, "M", Field::Drift),
    ] {
        assert_eq!(
            parse_body(&body("IIVDR", &VDR_FIELDS, &[(index, letter)])),
            Err(ParseError::InvalidUnit(field)),
            "letter {letter:?} at {index}"
        );
    }
    assert_eq!(
        parse_body(&body("IIVDR", &VDR_FIELDS, &[(0, "361.0")])),
        Err(ParseError::OutOfRange(Field::Set))
    );
    assert_eq!(
        parse_body(&body("IIVDR", &VDR_FIELDS, &[(4, "-0.1")])),
        Err(ParseError::OutOfRange(Field::Drift))
    );
}

// Criterion 4: WDC and WDR give the distance from here to a waypoint.
#[test]
fn wdc_and_wdr_distance_to_waypoint() {
    for (kind, address) in [("WDC", "GPWDC"), ("WDR", "GPWDR")] {
        let (distance, waypoint) = wdx(&format!("{address},1.2,N,MARK2"));
        assert_close(distance.expect("distance"), 1.2 * 1852.0, 1e-6, kind);
        assert_eq!(waypoint.expect("waypoint").as_str(), "MARK2", "{kind}");
        let (distance, waypoint) = wdx(&format!("{address},,N,"));
        assert!(distance.is_none() && waypoint.is_none(), "{kind}");
        for (bad, error) in [
            ("1.2,K,MARK2", ParseError::InvalidUnit(Field::Distance)),
            ("-1,N,MARK2", ParseError::OutOfRange(Field::Distance)),
            ("x,N,MARK2", ParseError::InvalidNumber(Field::Distance)),
        ] {
            assert_eq!(parse_body(&format!("{address},{bad}")), Err(error), "{bad}");
        }
        for bad in ["1.2,N", "1.2,N,MARK2,MARK1"] {
            assert!(matches!(
                parse_body(&format!("{address},{bad}")),
                Err(ParseError::FieldCount { .. })
            ));
        }
    }
}

fn wdx(body: &str) -> (Option<f64>, Option<WaypointId>) {
    match parse_body(body) {
        Ok(Sentence::Wdc(w)) => (w.distance, w.waypoint),
        Ok(Sentence::Wdr(w)) => (w.distance, w.waypoint),
        other => panic!("expected a WDC or WDR from {body}, got {other:?}"),
    }
}

// Criterion 4: WFM says whether the sender follows its route by itself.
#[test]
fn wfm_route_following() {
    let following = |body: &str| match parse_body(body) {
        Ok(Sentence::Wfm(w)) => w.following_route,
        other => panic!("expected a WFM from {body}, got {other:?}"),
    };
    assert_eq!(following("GPWFM,A"), Some(true));
    assert_eq!(following("GPWFM,V"), Some(false));
    assert_eq!(following("GPWFM,"), None);
    assert_eq!(
        parse_body("GPWFM,X"),
        Err(ParseError::InvalidIndicator(Field::RouteFollowing))
    );
    assert!(matches!(
        parse_body("GPWFM,A,A"),
        Err(ParseError::FieldCount { .. })
    ));
}

// --- SPEC-0016 (group 8: GSV, RTE, R00) -------------------------------------------------------

fn gsv(body: &str) -> Gsv {
    match parse_body(body) {
        Ok(Sentence::Gsv(g)) => g,
        other => panic!("expected a GSV from {body}, got {other:?}"),
    }
}

fn rte(body: &str) -> Rte {
    match parse_body(body) {
        Ok(Sentence::Rte(r)) => r,
        other => panic!("expected an RTE from {body}, got {other:?}"),
    }
}

fn r00(body: &str) -> R00 {
    match parse_body(body) {
        Ok(Sentence::R00(r)) => r,
        other => panic!("expected an R00 from {body}, got {other:?}"),
    }
}

fn ids(texts: &[&str]) -> Vec<WaypointId> {
    texts.iter().map(|t| WaypointId((*t).to_string())).collect()
}

// Criterion 1: the two public examples.
#[test]
fn gsv_examples() {
    let g = gsv(GSV);
    assert_eq!(g.talker.as_str(), "GP");
    assert_eq!((g.total_sentences, g.number), (3, 1));
    assert_eq!(g.satellites_in_view, Some(11));
    assert_eq!(g.signal_id, None);
    let expected = [
        (3, 3.0, 111.0),
        (4, 15.0, 270.0),
        (6, 1.0, 10.0),
        (13, 6.0, 292.0),
    ];
    assert_eq!(g.satellites.len(), expected.len());
    for (satellite, (id, elevation, azimuth)) in g.satellites.iter().zip(expected) {
        assert_eq!(satellite.id, Some(id));
        assert_angle_deg(satellite.elevation, elevation, "elevation");
        assert_angle_deg(satellite.azimuth, azimuth, "azimuth");
        assert_eq!(satellite.snr_db, Some(0.0));
    }

    // The last satellite has no SNR field at all.
    let g = gsv(GSV_LAST);
    assert_eq!(g.talker.as_str(), "GL");
    assert_eq!((g.total_sentences, g.number), (3, 3));
    assert_eq!(g.satellites_in_view, Some(9));
    assert_eq!(g.satellites.len(), 1);
    assert_eq!(g.satellites[0].id, Some(88));
    assert_angle_deg(g.satellites[0].elevation, 7.0, "elevation");
    assert_angle_deg(g.satellites[0].azimuth, 28.0, "azimuth");
    assert_eq!(g.satellites[0].snr_db, None);
}

// Criterion 2: every field of a block may be empty; an empty block is padding.
#[test]
fn gsv_empty_fields_and_padding() {
    // Only the empty field is absent.
    let first = |edit: usize| gsv(&body("GPGSV", &GSV_FIELDS, &[(edit, "")])).satellites[0].clone();
    assert_eq!(first(3).id, None);
    assert_eq!(first(3).snr_db, Some(0.0));
    assert_eq!(first(4).elevation, None);
    assert_eq!(first(4).id, Some(3));
    assert_eq!(first(5).azimuth, None);
    assert_eq!(first(6).snr_db, None);
    assert_eq!(first(6).id, Some(3));

    // An id with nothing else is a satellite; a block with nothing in it is padding.
    let g = gsv("GPGSV,1,1,03,07,,,,,,,,05,10,20,30");
    assert_eq!(g.satellites.len(), 2);
    assert_eq!(g.satellites[0].id, Some(7));
    assert_eq!(g.satellites[0].elevation, None);
    assert_eq!(g.satellites[1].id, Some(5));
    assert_eq!(g.satellites[1].snr_db, Some(30.0));

    // A sentence of padding only, as a receiver sends when nothing is in view.
    let g = gsv("GPGSV,1,1,00,,,,");
    assert_eq!(g.satellites_in_view, Some(0));
    assert!(g.satellites.is_empty());
    assert!(gsv("GPGSV,1,1,00").satellites.is_empty());
}

// Criterion 3: the ranges.
#[test]
fn gsv_ranges() {
    let with = |index: usize, text: &str| parse_body(&body("GPGSV", &GSV_FIELDS, &[(index, text)]));
    let range = |field| Err(ParseError::OutOfRange(field));
    let number = |field| Err(ParseError::InvalidNumber(field));

    // Total: 1 to 9, and a sentence cannot be placed without one.
    for bad in ["0", "10", "256", ""] {
        assert_eq!(with(0, bad), range(Field::Total), "total {bad:?}");
    }
    assert_eq!(with(0, "x"), number(Field::Total));
    assert!(with(0, "9").is_ok());
    // Number: 1 to the total.
    for bad in ["0", "4", "256", ""] {
        assert_eq!(with(1, bad), range(Field::Number), "number {bad:?}");
    }
    assert_eq!(with(1, "x"), number(Field::Number));
    assert!(with(1, "3").is_ok());

    // Satellites in view: a byte.
    assert_eq!(with(2, "256"), range(Field::Satellites));
    assert_eq!(with(2, "x"), number(Field::Satellites));
    assert_eq!(with(2, "-1"), number(Field::Satellites));
    assert!(with(2, "255").is_ok());
    // Id: 0 to 999, the bound of GSA (SPEC-0011, Decision 5), so a satellite is the same in both.
    assert_eq!(with(3, "1000"), range(Field::Satellite));
    assert_eq!(with(3, "65536"), range(Field::Satellite));
    assert_eq!(with(3, "x"), number(Field::Satellite));
    assert!(with(3, "999").is_ok());
    // Elevation: -90 to 90.
    for bad in ["-91", "90.1", "91"] {
        assert_eq!(with(4, bad), range(Field::Elevation), "elevation {bad:?}");
    }
    assert_eq!(with(4, "x"), number(Field::Elevation));
    assert_angle_deg(
        gsv(&body("GPGSV", &GSV_FIELDS, &[(4, "-90")])).satellites[0].elevation,
        -90.0,
        "south",
    );
    assert_angle_deg(
        gsv(&body("GPGSV", &GSV_FIELDS, &[(4, "90")])).satellites[0].elevation,
        90.0,
        "zenith",
    );
    // Azimuth: 0 to 360, and 360 is 0.
    for bad in ["-1", "360.1", "361"] {
        assert_eq!(with(5, bad), range(Field::Azimuth), "azimuth {bad:?}");
    }
    assert_eq!(with(5, "x"), number(Field::Azimuth));
    assert_angle_deg(
        gsv(&body("GPGSV", &GSV_FIELDS, &[(5, "360")])).satellites[0].azimuth,
        0.0,
        "north",
    );
    // SNR: 0 to 99 dB.
    for bad in ["-1", "99.1", "100"] {
        assert_eq!(with(6, bad), range(Field::Snr), "snr {bad:?}");
    }
    assert_eq!(with(6, "x"), number(Field::Snr));
    assert_eq!(
        gsv(&body("GPGSV", &GSV_FIELDS, &[(6, "99")])).satellites[0].snr_db,
        Some(99.0)
    );
}

// Criterion 4: three fields, blocks of four, then one more field or the first three of a block.
#[test]
fn gsv_field_counts() {
    let sentence = |count: usize| {
        let stream = ["1", "10", "100", "20"];
        let mut fields = vec!["1".to_string(), "1".to_string(), "5".to_string()];
        for i in 0..count.saturating_sub(3) {
            fields.push(stream[i % 4].to_string());
        }
        fields.truncate(count);
        format!("GPGSV,{}", fields.join(","))
    };
    for count in 3..=52 {
        let result = parse_body(&sentence(count));
        match (count - 3) % 4 {
            2 => assert_eq!(
                result,
                Err(ParseError::FieldCount { found: count }),
                "{count} fields"
            ),
            _ => {
                let g = match result {
                    Ok(Sentence::Gsv(g)) => g,
                    other => panic!("{count} fields: {other:?}"),
                };
                let blocks = (count - 3).div_ceil(4) - usize::from((count - 3) % 4 == 1);
                assert_eq!(g.satellites.len(), blocks, "{count} fields");
                assert_eq!(
                    g.signal_id.is_some(),
                    (count - 3) % 4 == 1,
                    "{count} fields"
                );
            }
        }
    }
    // Two fields are too few; a thirteenth block, or a signal id after twelve, is too many.
    assert_eq!(
        parse_body(&sentence(2)),
        Err(ParseError::FieldCount { found: 2 })
    );
    assert_eq!(
        parse_body(&sentence(54)),
        Err(ParseError::FieldCount { found: 54 })
    );
    assert_eq!(
        parse_body(&sentence(55)),
        Err(ParseError::FieldCount { found: 55 })
    );
    assert_eq!(
        parse_body(&sentence(56)),
        Err(ParseError::FieldCount { found: 56 })
    );
}

// SPEC-0032 criterion 7: the signal id is named on the talker's system.
#[test]
fn gsv_signal_is_named() {
    use crate::nmea0183::signal::{Constellation, Signal};
    let g = gsv("GAGSV,1,1,01,03,03,111,00,7");
    assert_eq!(
        g.signal(),
        Some(Signal {
            constellation: Constellation::Galileo,
            id: 7,
            name: Some("L1-BC")
        })
    );
    assert_eq!(g.signal_id.as_deref(), Some("7"));
    assert_eq!(
        gsv("GPGSV,1,1,01,03,03,111,00,1")
            .signal()
            .and_then(|s| s.name),
        Some("L1 C/A")
    );
    assert_eq!(gsv("GPGSV,1,1,01,03,03,111,00").signal(), None);
    assert_eq!(gsv("GPGSV,1,1,01,03,03,111,00,A1").signal(), None);
    assert_eq!(gsv("GNGSV,1,1,01,03,03,111,00,1").signal(), None);
    assert_eq!(
        gsv("GNGSV,1,1,01,03,03,111,00,1").signal_id.as_deref(),
        Some("1")
    );
}

// Criterion 5: the signal id.
#[test]
fn gsv_signal_id() {
    let g = gsv("GPGSV,1,1,01,03,03,111,00,1");
    assert_eq!(g.signal_id.as_deref(), Some("1"));
    assert_eq!(g.satellites.len(), 1);
    assert_eq!(
        gsv("GPGSV,1,1,01,03,03,111,00,A1").signal_id.as_deref(),
        Some("A1")
    );
    assert_eq!(gsv("GPGSV,1,1,01,03,03,111,00,").signal_id, None);
    // With no satellite at all.
    assert_eq!(gsv("GPGSV,1,1,00,7").signal_id.as_deref(), Some("7"));
    for bad in ["ABC", "a-", "1 ", "\u{1}", "-1"] {
        assert_eq!(
            parse_body(&format!("GPGSV,1,1,01,03,03,111,00,{bad}")),
            Err(ParseError::InvalidIndicator(Field::SignalId)),
            "{bad:?}"
        );
    }
}

// Criterion 11: the examples.
#[test]
fn rte_examples() {
    let r = rte("GPRTE,1,1,c,0");
    assert_eq!(r.talker.as_str(), "GP");
    assert_eq!((r.total_sentences, r.number), (1, 1));
    assert_eq!(r.mode, Some(RouteMode::Complete));
    assert_eq!(r.route_id, id("0"));
    assert!(r.waypoints.is_empty());

    let r = rte(RTE);
    assert_eq!((r.total_sentences, r.number), (2, 1));
    assert_eq!(r.mode, Some(RouteMode::Complete));
    assert_eq!(r.route_id, id("ROUTE1"));
    assert_eq!(r.waypoints, ids(&["A", "B", "C"]));
}

// Criterion 12: the mode.
#[test]
fn rte_modes() {
    let with = |mode: &str| parse_body(&body("GPRTE", &RTE_FIELDS, &[(2, mode)]));
    for (text, expected) in [
        ("c", Some(RouteMode::Complete)),
        ("C", Some(RouteMode::Complete)),
        ("w", Some(RouteMode::Working)),
        ("W", Some(RouteMode::Working)),
        ("", None),
    ] {
        assert_eq!(
            rte(&body("GPRTE", &RTE_FIELDS, &[(2, text)])).mode,
            expected
        );
    }
    for bad in ["x", "cc", "1", " ", "cw"] {
        assert_eq!(
            with(bad),
            Err(ParseError::InvalidIndicator(Field::Mode)),
            "{bad:?}"
        );
    }
}

// Criterion 13: the total and the number, as for GSV.
#[test]
fn rte_total_and_number() {
    let with = |index: usize, text: &str| parse_body(&body("GPRTE", &RTE_FIELDS, &[(index, text)]));
    for bad in ["0", "10", ""] {
        assert_eq!(
            with(0, bad),
            Err(ParseError::OutOfRange(Field::Total)),
            "{bad:?}"
        );
    }
    for bad in ["0", "3", ""] {
        assert_eq!(
            with(1, bad),
            Err(ParseError::OutOfRange(Field::Number)),
            "{bad:?}"
        );
    }
    assert_eq!(with(0, "x"), Err(ParseError::InvalidNumber(Field::Total)));
    assert_eq!(with(1, "x"), Err(ParseError::InvalidNumber(Field::Number)));
    assert!(with(0, "9").is_ok());
    assert!(with(1, "2").is_ok());
}

// Criterion 14: the entries.
#[test]
fn rte_waypoint_entries() {
    // Absent route id, and an id kept as sent.
    assert_eq!(rte(&body("GPRTE", &RTE_FIELDS, &[(3, "")])).route_id, None);
    assert_eq!(
        rte(&body("GPRTE", &RTE_FIELDS, &[(3, "Route 1")])).route_id,
        id("Route 1")
    );
    // Empty entries at the end are dropped; the list before them is intact.
    assert_eq!(rte("GPRTE,1,1,c,R1,A,B,,,").waypoints, ids(&["A", "B"]));
    assert!(rte("GPRTE,1,1,c,R1,,,").waypoints.is_empty());
    // An empty entry before another is an error, even the first.
    for bad in [
        "GPRTE,1,1,c,R1,A,,B",
        "GPRTE,1,1,c,R1,,A",
        "GPRTE,1,1,c,R1,A,,,B,",
    ] {
        assert_eq!(parse_body(bad), Err(ParseError::EmptyRouteEntry), "{bad:?}");
    }
    // A control character, in the id and in a waypoint.
    let bad = Err(ParseError::InvalidWaypointId(Field::WaypointId));
    assert_eq!(
        parse_body(&body("GPRTE", &RTE_FIELDS, &[(3, "\u{1}")])),
        bad
    );
    assert_eq!(parse_body(&body("GPRTE", &RTE_FIELDS, &[(5, "B\t")])), bad);
    // The most the framing allows: 119 one-character waypoints.
    let many = format!("GPRTE,1,1,c,R{}", ",W".repeat(119));
    assert_eq!(rte(&many).waypoints.len(), 119);
}

// Criterion 15: R00.
#[test]
fn r00_examples() {
    let r = r00(R00);
    assert_eq!(r.talker.as_str(), "GP");
    assert_eq!(r.waypoints, ids(&["A", "B", "C"]));
    // One empty field is an empty list; trailing empties are dropped, a middle one is an error.
    assert!(r00("GPR00,").waypoints.is_empty());
    assert_eq!(r00("GPR00,A,B,,").waypoints, ids(&["A", "B"]));
    assert_eq!(parse_body("GPR00,A,,C"), Err(ParseError::EmptyRouteEntry));
    assert_eq!(parse_body("GPR00,,A"), Err(ParseError::EmptyRouteEntry));
    assert_eq!(
        parse_body(&body("GPR00", &R00_FIELDS, &[(1, "\u{1}")])),
        Err(ParseError::InvalidWaypointId(Field::WaypointId))
    );
    assert_eq!(
        parse_body("GPR00"),
        Err(ParseError::FieldCount { found: 0 })
    );
}

// --- SPEC-0017 (group 9: XDR) -----------------------------------------------------------------

fn xdr(body: &str) -> Xdr {
    match parse_body(body) {
        Ok(Sentence::Xdr(x)) => x,
        other => panic!("expected an XDR from {body}, got {other:?}"),
    }
}

fn group(kind: &str, value: f64, unit: &str, name: &str) -> Transducer {
    let text = |t: &str| (!t.is_empty()).then(|| t.to_string());
    Transducer {
        kind: text(kind),
        value: Some(value),
        unit: text(unit),
        name: text(name),
    }
}

// Criterion 1: the public example.
#[test]
fn xdr_example() {
    let x = xdr(XDR);
    assert_eq!(x.talker.as_str(), "HC");
    assert_eq!(
        x.groups,
        vec![
            group("A", 171.0, "D", "PITCH"),
            group("A", -37.0, "D", "ROLL"),
            group("G", 367.0, "", "MAGX"),
            group("G", 2420.0, "", "MAGY"),
            group("G", -8984.0, "", "MAGZ"),
        ]
    );
}

// Criterion 2: each field of a group may be empty, and only that one is absent.
#[test]
fn xdr_empty_fields() {
    for (index, check) in [(0, 0usize), (1, 1), (2, 2), (3, 3)] {
        let x = xdr(&body("HCXDR", &XDR_FIELDS, &[(index, "")]));
        let first = &x.groups[0];
        let absent = [
            first.kind.is_none(),
            first.value.is_none(),
            first.unit.is_none(),
            first.name.is_none(),
        ];
        for (i, is_absent) in absent.iter().enumerate() {
            assert_eq!(*is_absent, i == check, "field {index}, part {i}");
        }
        assert_eq!(x.groups.len(), 5, "the other groups are untouched");
        assert_eq!(x.groups[1], group("A", -37.0, "D", "ROLL"));
    }
    // Groups that are all empty are groups (Decision 3), in any place.
    let x = xdr("HCXDR,,,,,A,1,D,N,,,,");
    assert_eq!(x.groups.len(), 3);
    assert_eq!(
        x.groups[0],
        Transducer {
            kind: None,
            value: None,
            unit: None,
            name: None
        }
    );
    assert_eq!(x.groups[1], group("A", 1.0, "D", "N"));
    assert_eq!(x.groups[2], x.groups[0]);
    assert_eq!(xdr("HCXDR,,,,").groups.len(), 1);
}

// Criterion 3: the value.
#[test]
fn xdr_values() {
    let with = |text: &str| parse_body(&body("HCXDR", &XDR_FIELDS, &[(1, text)]));
    for (text, expected) in [
        ("0", 0.0),
        ("-0", 0.0),
        ("12.5", 12.5),
        ("+3", 3.0),
        ("-8984", -8984.0),
        ("00042", 42.0),
    ] {
        assert_eq!(
            xdr(&body("HCXDR", &XDR_FIELDS, &[(1, text)])).groups[0].value,
            Some(expected),
            "{text:?}"
        );
    }
    for bad in ["x", "1e3", "1 2", "NaN", "inf", "--1"] {
        assert_eq!(
            with(bad),
            Err(ParseError::InvalidNumber(Field::Value)),
            "{bad:?}"
        );
    }
    assert_eq!(with("x"), Err(ParseError::InvalidNumber(Field::Value)));
    // A bad value in a later group rejects the sentence too.
    assert_eq!(
        parse_body(&body("HCXDR", &XDR_FIELDS, &[(17, "?")])),
        Err(ParseError::InvalidNumber(Field::Value))
    );
}

// Criterion 4: the text fields are kept as sent.
#[test]
fn xdr_text_fields() {
    let x = xdr("HCXDR,ab,1,m/s,Tank 1 (port)");
    assert_eq!(x.groups[0].kind.as_deref(), Some("ab"));
    assert_eq!(x.groups[0].unit.as_deref(), Some("m/s"));
    assert_eq!(x.groups[0].name.as_deref(), Some("Tank 1 (port)"));
    // A name as long as the framing allows.
    let long = "N".repeat(200);
    let x = xdr(&format!("HCXDR,A,1,D,{long}"));
    assert_eq!(x.groups[0].name.as_deref(), Some(long.as_str()));
    // A control character, in each text field.
    for (index, field) in [
        (0, Field::TransducerType),
        (2, Field::Unit),
        (3, Field::Name),
    ] {
        assert_eq!(
            parse_body(&body("HCXDR", &XDR_FIELDS, &[(index, "\u{1}")])),
            Err(ParseError::InvalidIndicator(field)),
            "field {index}"
        );
        assert_eq!(
            parse_body(&body("HCXDR", &XDR_FIELDS, &[(index + 4, "\t")])),
            Err(ParseError::InvalidIndicator(field)),
            "field {}",
            index + 4
        );
    }
    // The same in the last group.
    assert_eq!(
        parse_body(&body("HCXDR", &XDR_FIELDS, &[(19, "\u{7f}")])),
        Err(ParseError::InvalidIndicator(Field::Name))
    );
}

// Criterion 5: groups of four.
#[test]
fn xdr_field_counts() {
    let sentence = |count: usize| {
        let group = ["A", "1", "D", "N"];
        let fields: Vec<&str> = (0..count).map(|i| group[i % 4]).collect();
        format!("HCXDR,{}", fields.join(","))
    };
    for count in 1..=48 {
        let result = parse_body(&sentence(count));
        if count % 4 == 0 {
            assert_eq!(xdr(&sentence(count)).groups.len(), count / 4, "{count}");
        } else {
            assert_eq!(
                result,
                Err(ParseError::FieldCount { found: count }),
                "{count} fields"
            );
        }
    }
    assert_eq!(
        parse_body("HCXDR"),
        Err(ParseError::FieldCount { found: 0 })
    );
    // The most the framing allows: 61 groups of empty fields, and no more.
    assert_eq!(xdr(&format!("HCXDR{}", ",".repeat(244))).groups.len(), 61);
    // 245 fields still fit the framing and are not a whole number of groups.
    assert_eq!(
        parse_body(&format!("HCXDR{}", ",".repeat(245))),
        Err(ParseError::FieldCount { found: 245 })
    );
}

// Criterion 6: nothing is merged, reordered or dropped.
#[test]
fn xdr_groups_are_not_merged() {
    let x = xdr("HCXDR,C,21.5,C,TEMP,C,21.5,C,TEMP,C,18.0,C,AIR,C,21.5,C,TEMP");
    let names: Vec<_> = x.groups.iter().map(|g| g.name.as_deref()).collect();
    assert_eq!(
        names,
        [Some("TEMP"), Some("TEMP"), Some("AIR"), Some("TEMP")]
    );
    assert_eq!(x.groups[0], x.groups[1]);
}

// --- SPEC-0018 (group 10: TXT, ALR, ACK, PGRME, PGRMZ, PASHR) ---------------------------------

fn txt(body: &str) -> Txt {
    match parse_body(body) {
        Ok(Sentence::Txt(t)) => t,
        other => panic!("expected a TXT from {body}, got {other:?}"),
    }
}

fn alr(body: &str) -> Alr {
    match parse_body(body) {
        Ok(Sentence::Alr(a)) => a,
        other => panic!("expected an ALR from {body}, got {other:?}"),
    }
}

fn ack(body: &str) -> Ack {
    match parse_body(body) {
        Ok(Sentence::Ack(a)) => a,
        other => panic!("expected an ACK from {body}, got {other:?}"),
    }
}

fn pgrme(body: &str) -> Pgrme {
    match parse_body(body) {
        Ok(Sentence::Pgrme(p)) => p,
        other => panic!("expected a PGRME from {body}, got {other:?}"),
    }
}

fn pgrmz(body: &str) -> Pgrmz {
    match parse_body(body) {
        Ok(Sentence::Pgrmz(p)) => p,
        other => panic!("expected a PGRMZ from {body}, got {other:?}"),
    }
}

fn pashr(body: &str) -> Pashr {
    match parse_body(body) {
        Ok(Sentence::Pashr(p)) => p,
        other => panic!("expected a PASHR from {body}, got {other:?}"),
    }
}

/// The proprietary sentences: their examples and the cases that are absent or rejected.
const PROPRIETARY_CORPUS: &[Example] = &[
    ex("GRME", Valid, PGRME),
    ex("GRME", Absent("horizontal"), "PGRME,,M,45.0,M,25.0,M"),
    ex("GRME", Absent("vertical"), "PGRME,15.0,M,,M,25.0,M"),
    ex("GRME", Absent("spherical"), "PGRME,15.0,M,45.0,M,,M"),
    ex(
        "GRME",
        Rejected(ParseError::InvalidUnit(Field::Error)),
        "PGRME,15.0,F,45.0,M,25.0,M",
    ),
    ex("GRMZ", Valid, PGRMZ),
    ex("GRMZ", Absent("altitude"), "PGRMZ,,f,3"),
    ex("GRMZ", Absent("fix"), "PGRMZ,2282,f,"),
    ex(
        "GRMZ",
        Rejected(ParseError::InvalidIndicator(Field::Mode)),
        "PGRMZ,2282,f,4",
    ),
    ex("GRMM", Valid, PGRMM),
    ex("GRMM", Absent("datum"), "PGRMM,"),
    ex(
        "GRMM",
        Rejected(ParseError::FieldCount { found: 2 }),
        "PGRMM,WGS 84,x",
    ),
    ex("NKEP,01", Valid, PNKEP01),
    ex("NKEP,01", Absent("target_speed"), "PNKEP,01,,,,"),
    ex(
        "NKEP,01",
        Rejected(ParseError::InvalidUnit(Field::Speed)),
        "PNKEP,01,8.3,F,15.4,K",
    ),
    ex("NKEP,02", Valid, PNKEP02),
    ex("NKEP,02", Absent("next_tack_course"), "PNKEP,02,"),
    ex(
        "NKEP,02",
        Rejected(ParseError::OutOfRange(Field::Course)),
        "PNKEP,02,361",
    ),
    ex("NKEP,03", Valid, PNKEP03),
    ex("NKEP,03", Absent("optimum_angle"), "PNKEP,03,,55.2,67.1"),
    ex(
        "NKEP,03",
        Absent("upwind_performance"),
        "PNKEP,03,152.0,,67.1",
    ),
    ex(
        "NKEP,03",
        Absent("downwind_performance"),
        "PNKEP,03,152.0,55.2,",
    ),
    ex(
        "NKEP,03",
        Rejected(ParseError::OutOfRange(Field::Performance)),
        "PNKEP,03,152.0,-1,67.1",
    ),
    ex("RDID", Valid, PRDID),
    ex("RDID", Absent("pitch"), "PRDID,,2.34,230.34"),
    ex("RDID", Absent("roll"), "PRDID,-10.37,,230.34"),
    ex("RDID", Absent("heading"), "PRDID,-10.37,2.34,"),
    ex(
        "RDID",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "PRDID,-10.37,2.34,361",
    ),
    ex("HTRO", Valid, PHTRO),
    ex("HTRO", Absent("pitch"), "PHTRO,,,2.50,T"),
    ex("HTRO", Absent("roll"), "PHTRO,10.37,P,,"),
    ex(
        "HTRO",
        Rejected(ParseError::InvalidIndicator(Field::Pitch)),
        "PHTRO,10.37,X,2.50,T",
    ),
    ex("SKPDPT", Valid, PSKPDPT),
    ex("SKPDPT", Absent("depth"), "PSKPDPT,,+00.0,0010,9,03,FWD"),
    ex("SKPDPT", Absent("offset"), "PSKPDPT,0002.5,,0010,9,03,FWD"),
    ex("SKPDPT", Absent("range"), "PSKPDPT,0002.5,+00.0,,9,03,FWD"),
    ex(
        "SKPDPT",
        Absent("echo_strength"),
        "PSKPDPT,0002.5,+00.0,0010,,03,FWD",
    ),
    ex(
        "SKPDPT",
        Absent("channel"),
        "PSKPDPT,0002.5,+00.0,0010,9,,FWD",
    ),
    ex(
        "SKPDPT",
        Absent("location"),
        "PSKPDPT,0002.5,+00.0,0010,9,03,",
    ),
    ex(
        "SKPDPT",
        Rejected(ParseError::OutOfRange(Field::Depth)),
        "PSKPDPT,-1,+00.0,0010,9,03,FWD",
    ),
    ex("SXN,20", Valid, PSXN20),
    ex("SXN,20", Absent("position_quality"), "PSXN,20,,1,2,0"),
    ex("SXN,20", Absent("height_quality"), "PSXN,20,0,,2,0"),
    ex("SXN,20", Absent("heading_quality"), "PSXN,20,0,1,,0"),
    ex("SXN,20", Absent("attitude_quality"), "PSXN,20,0,1,2,"),
    ex(
        "SXN,20",
        Rejected(ParseError::OutOfRange(Field::Quality)),
        "PSXN,20,3,1,2,0",
    ),
    ex("SXN,23", Valid, PSXN23),
    ex("SXN,23", Absent("roll"), "PSXN,23,,-0.97,298.57,0.13"),
    ex("SXN,23", Absent("pitch"), "PSXN,23,0.30,,298.57,0.13"),
    ex("SXN,23", Absent("heading"), "PSXN,23,0.30,-0.97,,0.13"),
    ex("SXN,23", Absent("heave"), "PSXN,23,0.30,-0.97,298.57,"),
    ex(
        "SXN,23",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "PSXN,23,0.30,-0.97,361,0.13",
    ),
    ex("TNL,AVR", Valid, PTNLAVR),
    ex(
        "TNL,AVR",
        Absent("time"),
        "PTNL,AVR,,+52.1531,Yaw,-0.0806,Tilt,1.5,Roll,12.575,3,1.4,16",
    ),
    ex(
        "TNL,AVR",
        Absent("yaw"),
        "PTNL,AVR,212405.20,,,-0.0806,Tilt,1.5,Roll,12.575,3,1.4,16",
    ),
    ex(
        "TNL,AVR",
        Absent("tilt"),
        "PTNL,AVR,212405.20,+52.1531,Yaw,,,1.5,Roll,12.575,3,1.4,16",
    ),
    ex(
        "TNL,AVR",
        Absent("roll"),
        "PTNL,AVR,212405.20,+52.1531,Yaw,-0.0806,Tilt,,,12.575,3,1.4,16",
    ),
    ex(
        "TNL,AVR",
        Absent("baseline"),
        "PTNL,AVR,212405.20,+52.1531,Yaw,-0.0806,Tilt,1.5,Roll,,3,1.4,16",
    ),
    ex(
        "TNL,AVR",
        Absent("quality"),
        "PTNL,AVR,212405.20,+52.1531,Yaw,-0.0806,Tilt,1.5,Roll,12.575,,1.4,16",
    ),
    ex(
        "TNL,AVR",
        Absent("pdop"),
        "PTNL,AVR,212405.20,+52.1531,Yaw,-0.0806,Tilt,1.5,Roll,12.575,3,,16",
    ),
    ex(
        "TNL,AVR",
        Absent("satellites"),
        "PTNL,AVR,212405.20,+52.1531,Yaw,-0.0806,Tilt,1.5,Roll,12.575,3,1.4,",
    ),
    ex(
        "TNL,AVR",
        Rejected(ParseError::InvalidUnit(Field::Heading)),
        "PTNL,AVR,212405.20,+52.1531,Tilt,-0.0806,Tilt,1.5,Roll,12.575,3,1.4,16",
    ),
    ex("FEC,GPatt", Valid, PFECATT),
    ex("FEC,GPatt", Absent("heading"), "PFEC,GPatt,,+01.2,-03.4"),
    ex("FEC,GPatt", Absent("pitch"), "PFEC,GPatt,298.5,,-03.4"),
    ex("FEC,GPatt", Absent("roll"), "PFEC,GPatt,298.5,+01.2,"),
    ex(
        "FEC,GPatt",
        Rejected(ParseError::OutOfRange(Field::Heading)),
        "PFEC,GPatt,361,+01.2,-03.4",
    ),
    ex("FEC,GPhve", Valid, PFECHVE),
    ex("FEC,GPhve", Absent("heave"), "PFEC,GPhve,,A"),
    ex(
        "FEC,GPhve",
        Rejected(ParseError::InvalidNumber(Field::Heave)),
        "PFEC,GPhve,x,A",
    ),
    ex("ASHR", Valid, PASHR),
    ex(
        "ASHR",
        Absent("time"),
        "PASHR,,224.19,T,-01.26,+00.83,+00.00,0.101,0.113,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("heading"),
        "PASHR,085335.000,,T,-01.26,+00.83,+00.00,0.101,0.113,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("roll"),
        "PASHR,085335.000,224.19,T,,+00.83,+00.00,0.101,0.113,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("pitch"),
        "PASHR,085335.000,224.19,T,-01.26,,+00.00,0.101,0.113,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("heave"),
        "PASHR,085335.000,224.19,T,-01.26,+00.83,,0.101,0.113,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("roll_accuracy"),
        "PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,,0.113,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("pitch_accuracy"),
        "PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,0.101,,0.267,1,0",
    ),
    ex(
        "ASHR",
        Absent("heading_accuracy"),
        "PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,0.101,0.113,,1,0",
    ),
    ex(
        "ASHR",
        Absent("aiding"),
        "PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,0.101,0.113,0.267,,0",
    ),
    ex(
        "ASHR",
        Absent("imu"),
        "PASHR,085335.000,224.19,T,-01.26,+00.83,+00.00,0.101,0.113,0.267,1,",
    ),
    ex(
        "ASHR",
        Rejected(ParseError::InvalidUnit(Field::Heading)),
        "PASHR,085335.000,224.19,M,-01.26,+00.83,+00.00,0.101,0.113,0.267,1,0",
    ),
];

#[test]
fn proprietary_sentences_have_examples() {
    assert_eq!(PROPRIETARY.len(), 15, "the table of proprietary sentences");
    for entry in PROPRIETARY {
        let own: Vec<&Example> = PROPRIETARY_CORPUS
            .iter()
            .filter(|e| e.sentence_type == entry.sentence_type)
            .collect();
        assert!(
            own.iter().any(|e| matches!(e.kind, Valid)),
            "{}",
            entry.sentence_type
        );
        assert!(
            own.iter().any(|e| matches!(e.kind, Rejected(_))),
            "{}",
            entry.sentence_type
        );
        for case in entry.absent_cases {
            assert!(
                own.iter()
                    .any(|e| matches!(e.kind, Absent(name) if name == *case)),
                "{}: no example with {case} absent",
                entry.sentence_type
            );
        }
        for e in own {
            let result = parse_body(e.body);
            match e.kind {
                Valid => {
                    let s = result.unwrap_or_else(|err| panic!("{}: {err:?}", e.body));
                    assert_eq!(s.sentence_type(), entry.sentence_type, "{}", e.body);
                    assert_eq!(s.talker(), "P");
                }
                Absent(case) => {
                    let s = result.unwrap_or_else(|err| panic!("{}: {err:?}", e.body));
                    assert!(is_absent(&s, case), "{}: {case} should be absent", e.body);
                }
                Rejected(expected) => assert_eq!(result, Err(expected), "{}", e.body),
            }
        }
    }
    for example in PROPRIETARY_CORPUS {
        assert!(
            PROPRIETARY
                .iter()
                .any(|e| e.sentence_type == example.sentence_type),
            "{}",
            example.body
        );
    }
}

/// Too few and too many fields, for each proprietary sentence.
#[test]
fn proprietary_field_counts() {
    for (address, base, min, max) in [
        ("PGRME", PGRME_FIELDS.to_vec(), 6, 6),
        ("PGRMZ", PGRMZ_FIELDS.to_vec(), 3, 3),
        ("PASHR", PASHR_FIELDS.to_vec(), 11, 11),
        ("PGRMM", PGRMM_FIELDS.to_vec(), 1, 1),
        ("PNKEP", PNKEP01_FIELDS.to_vec(), 5, 5),
        ("PNKEP", PNKEP02_FIELDS.to_vec(), 2, 2),
        ("PNKEP", PNKEP03_FIELDS.to_vec(), 4, 4),
        ("PRDID", PRDID_FIELDS.to_vec(), 3, 3),
        ("PHTRO", PHTRO_FIELDS.to_vec(), 4, 4),
        ("PSKPDPT", PSKPDPT_FIELDS.to_vec(), 6, 6),
        ("PSXN", PSXN20_FIELDS.to_vec(), 5, 5),
        ("PSXN", PSXN23_FIELDS.to_vec(), 5, 5),
        ("PTNL", PTNLAVR_FIELDS.to_vec(), 12, 12),
        ("PFEC", PFECATT_FIELDS.to_vec(), 4, 4),
        ("PFEC", PFECHVE_FIELDS.to_vec(), 3, 3),
    ] {
        // With one field at least, too few is no comma at all.
        let few = if min == 1 {
            address.to_string()
        } else {
            format!("{address},{}", base[..min - 1].join(","))
        };
        assert_eq!(
            parse_body(&few),
            Err(ParseError::FieldCount { found: min - 1 }),
            "{address}"
        );
        let mut many = base.clone();
        many.resize(max + 1, "");
        assert_eq!(
            parse_body(&format!("{address},{}", many.join(","))),
            Err(ParseError::FieldCount { found: max + 1 }),
            "{address}"
        );
        // Where the first field names the message, the bare address names none (SPEC-0125).
        let bare = parse_body(address);
        if ["PNKEP", "PSXN", "PTNL", "PFEC"].contains(&address) {
            assert!(
                matches!(bare, Ok(Sentence::Unsupported(_))),
                "{address}: {bare:?}"
            );
        } else {
            assert_eq!(bare, Err(ParseError::FieldCount { found: 0 }), "{address}");
        }
    }
}

// SPEC-0018, criterion 13: only the listed ones.
#[test]
fn only_listed_proprietary_sentences_are_decoded() {
    // A decoder that rejects everything must not pass.
    assert!(parse_body(PGRMZ).is_ok());
    let unsupported = |talker: &str, sentence_type: &str| {
        Ok(Sentence::Unsupported(Unsupported {
            talker: talker.to_string(),
            sentence_type: sentence_type.to_string(),
        }))
    };
    assert_eq!(parse_body("PGRMF,1"), unsupported("P", "GRMF"));
    assert_eq!(parse_body("PGRMO,,3"), unsupported("P", "GRMO"));
    assert_eq!(parse_body("PASHS,RST"), unsupported("P", "ASHS"));
    // A standard sentence whose type happens to be a vendor's is not the vendor's.
    assert_eq!(parse_body("GPGRMZ,2282,f,3"), unsupported("GP", "GRMZ"));
}

// Criterion 1: TXT.
#[test]
fn txt_example() {
    let t = txt(TXT);
    assert_eq!(t.talker.as_str(), "GN");
    assert_eq!((t.total_sentences, t.number), (1, 1));
    assert_eq!(t.text_id, Some(2));
    assert_eq!(t.text.as_deref(), Some("u-blox AG - www.u-blox.com"));
}

// Criterion 2: TXT numbers.
#[test]
fn txt_numbers() {
    let with = |index: usize, text: &str| parse_body(&body("GNTXT", &TXT_FIELDS, &[(index, text)]));
    for bad in ["0", "00", "100", "256", ""] {
        assert_eq!(
            with(0, bad),
            Err(ParseError::OutOfRange(Field::Total)),
            "total {bad:?}"
        );
    }
    assert_eq!(with(0, "x"), Err(ParseError::InvalidNumber(Field::Total)));
    assert_eq!(
        txt(&body("GNTXT", &TXT_FIELDS, &[(0, "99"), (1, "99")])).total_sentences,
        99
    );
    for bad in ["0", "02", "256", ""] {
        assert_eq!(
            with(1, bad),
            Err(ParseError::OutOfRange(Field::Number)),
            "number {bad:?}"
        );
    }
    assert_eq!(with(1, "x"), Err(ParseError::InvalidNumber(Field::Number)));
    assert_eq!(with(2, "100"), Err(ParseError::OutOfRange(Field::TextId)));
    assert_eq!(with(2, "x"), Err(ParseError::InvalidNumber(Field::TextId)));
    assert_eq!(
        with(2, "1.5"),
        Err(ParseError::InvalidNumber(Field::TextId))
    );
    assert_eq!(txt(&body("GNTXT", &TXT_FIELDS, &[(2, "")])).text_id, None);
    assert_eq!(
        txt(&body("GNTXT", &TXT_FIELDS, &[(2, "0")])).text_id,
        Some(0)
    );
    assert_eq!(
        txt(&body("GNTXT", &TXT_FIELDS, &[(2, "99")])).text_id,
        Some(99)
    );
}

// Criterion 3: TXT text.
#[test]
fn txt_text() {
    for text in ["hello world", "  padded  ", "ANTSTATUS=OPEN", "a"] {
        assert_eq!(
            txt(&body("GNTXT", &TXT_FIELDS, &[(3, text)]))
                .text
                .as_deref(),
            Some(text)
        );
    }
    assert_eq!(txt(&body("GNTXT", &TXT_FIELDS, &[(3, "")])).text, None);
    assert_eq!(
        parse_body(&body("GNTXT", &TXT_FIELDS, &[(3, "a\u{1}b")])),
        Err(ParseError::InvalidIndicator(Field::Text))
    );
    // Receivers write commas in their texts: the rest of the sentence is the text (Decision 2).
    assert_eq!(
        txt("GNTXT,01,01,02,GPS GLO, SEL:  GPS,,x").text.as_deref(),
        Some("GPS GLO, SEL:  GPS,,x")
    );
}

// Criterion 6: ALR.
#[test]
fn alr_example() {
    let a = alr(ALR);
    assert_eq!(a.talker.as_str(), "GP");
    let time = a.time.expect("time");
    assert_eq!((time.hour, time.minute), (12, 30));
    assert_close(time.second, 45.0, 1e-9, "second");
    assert_eq!(a.alarm, Some(15));
    assert_eq!(a.threshold_exceeded, Some(true));
    assert_eq!(a.acknowledged, Some(false));
    assert_eq!(a.text.as_deref(), Some("Depth alarm"));
    let b = alr("GPALR,000000.00,999,V,A,Engine");
    assert_eq!(b.alarm, Some(999));
    assert_eq!(b.threshold_exceeded, Some(false));
    assert_eq!(b.acknowledged, Some(true));
}

// Criterion 7: ALR fields.
#[test]
fn alr_fields() {
    let with = |index: usize, text: &str| parse_body(&body("GPALR", &ALR_FIELDS, &[(index, text)]));
    // Only the empty field is absent.
    let empty = |index: usize| alr(&body("GPALR", &ALR_FIELDS, &[(index, "")]));
    assert_eq!(empty(0).time, None);
    assert_eq!(empty(0).alarm, Some(15));
    assert_eq!(empty(1).alarm, None);
    assert_eq!(empty(1).threshold_exceeded, Some(true));
    assert_eq!(empty(2).threshold_exceeded, None);
    assert_eq!(empty(2).acknowledged, Some(false));
    assert_eq!(empty(3).acknowledged, None);
    assert_eq!(empty(3).threshold_exceeded, Some(true));
    assert_eq!(empty(4).text, None);
    assert_eq!(empty(4).alarm, Some(15));
    // The alarm number.
    assert_eq!(with(1, "1000"), Err(ParseError::OutOfRange(Field::Alarm)));
    assert_eq!(with(1, "65536"), Err(ParseError::OutOfRange(Field::Alarm)));
    assert_eq!(with(1, "x"), Err(ParseError::InvalidNumber(Field::Alarm)));
    assert_eq!(with(1, "-1"), Err(ParseError::InvalidNumber(Field::Alarm)));
    assert_eq!(alr(&body("GPALR", &ALR_FIELDS, &[(1, "0")])).alarm, Some(0));
    // The letters, upper case only.
    for bad in ["a", "X", "AA", "1"] {
        assert_eq!(
            with(2, bad),
            Err(ParseError::InvalidIndicator(Field::Condition)),
            "{bad:?}"
        );
        assert_eq!(
            with(3, bad),
            Err(ParseError::InvalidIndicator(Field::Acknowledge)),
            "{bad:?}"
        );
    }
    // The text.
    assert_eq!(
        with(4, "a\tb"),
        Err(ParseError::InvalidIndicator(Field::Text))
    );
    assert_eq!(
        alr(&body("GPALR", &ALR_FIELDS, &[(4, "Low  battery 12.1V")]))
            .text
            .as_deref(),
        Some("Low  battery 12.1V")
    );
}

// Criterion 8: counts, and ACK.
#[test]
fn alr_and_ack_field_counts() {
    assert_eq!(ack(ACK).alarm, Some(15));
    assert_eq!(ack("GPACK,0").alarm, Some(0));
    assert_eq!(ack("GPACK,999").alarm, Some(999));
    assert_eq!(ack("GPACK,").alarm, None);
    assert_eq!(
        parse_body("GPACK,1000"),
        Err(ParseError::OutOfRange(Field::Alarm))
    );
    assert_eq!(
        parse_body("GPACK,x"),
        Err(ParseError::InvalidNumber(Field::Alarm))
    );
    assert_eq!(
        parse_body("GPACK"),
        Err(ParseError::FieldCount { found: 0 })
    );
    assert_eq!(
        parse_body("GPACK,1,2"),
        Err(ParseError::FieldCount { found: 2 })
    );
    assert_eq!(
        parse_body("GPALR,123045.00,015,A,V"),
        Err(ParseError::FieldCount { found: 4 })
    );
    assert_eq!(
        parse_body("GPALR,123045.00,015,A,V,text,more"),
        Err(ParseError::FieldCount { found: 6 })
    );
}

// Criterion 9: PGRME.
#[test]
fn pgrme_example_and_unit() {
    let p = pgrme(PGRME);
    assert_eq!(p.horizontal, Some(15.0));
    assert_eq!(p.vertical, Some(45.0));
    assert_eq!(p.spherical, Some(25.0));
    assert_eq!(parse_body(PGRME).expect("decodes").talker(), "P");
    // A unit that is not `M`, or missing next to a value, is rejected, in each of the three places.
    for index in [1, 3, 5] {
        for bad in ["F", "m", "", "MM"] {
            assert_eq!(
                parse_body(&body("PGRME", &PGRME_FIELDS, &[(index, bad)])),
                Err(ParseError::InvalidUnit(Field::Error)),
                "unit {index} {bad:?}"
            );
        }
    }
    assert_eq!(
        parse_body(&body("PGRME", &PGRME_FIELDS, &[(0, "-1")])),
        Err(ParseError::OutOfRange(Field::Error))
    );
    assert_eq!(
        parse_body(&body("PGRME", &PGRME_FIELDS, &[(2, "x")])),
        Err(ParseError::InvalidNumber(Field::Error))
    );
    assert_eq!(
        pgrme(&body("PGRME", &PGRME_FIELDS, &[(4, "0")])).spherical,
        Some(0.0)
    );
}

// Criterion 10: PGRMZ.
#[test]
fn pgrmz_example_and_mode() {
    let p = pgrmz(PGRMZ);
    assert_close(
        p.altitude.expect("altitude"),
        2282.0 * 0.3048,
        1e-9,
        "altitude",
    );
    assert_eq!(p.fix, Some(FixDimension::ThreeD));
    assert_close(
        pgrmz("PGRMZ,-12,f,2").altitude.expect("altitude"),
        -12.0 * 0.3048,
        1e-9,
        "below sea level",
    );
    assert_eq!(pgrmz("PGRMZ,0,f,1").fix, Some(FixDimension::NoFix));
    assert_eq!(pgrmz("PGRMZ,0,f,2").fix, Some(FixDimension::TwoD));
    for bad in ["0", "4", "x", "33", " 3"] {
        assert_eq!(
            parse_body(&format!("PGRMZ,2282,f,{bad}")),
            Err(ParseError::InvalidIndicator(Field::Mode)),
            "{bad:?}"
        );
    }
    for bad in ["F", "M", "m", ""] {
        assert_eq!(
            parse_body(&format!("PGRMZ,2282,{bad},3")),
            Err(ParseError::InvalidUnit(Field::Altitude)),
            "{bad:?}"
        );
    }
    // A missing unit is an error only when the value is present.
    assert_eq!(pgrmz("PGRMZ,,,3").altitude, None);
    assert_eq!(
        parse_body("PGRMZ,x,f,3"),
        Err(ParseError::InvalidNumber(Field::Altitude))
    );
}

// Criterion 11: PASHR.
#[test]
fn pashr_example() {
    let p = pashr(PASHR);
    let time = p.time.expect("time");
    assert_eq!((time.hour, time.minute), (8, 53));
    assert_close(time.second, 35.0, 1e-9, "second");
    assert_angle_deg(p.heading, 224.19, "heading");
    assert_angle_deg(p.roll, -1.26, "roll");
    assert_angle_deg(p.pitch, 0.83, "pitch");
    assert_eq!(p.heave, Some(0.0));
    assert_angle_deg(p.roll_accuracy, 0.101, "roll accuracy");
    assert_angle_deg(p.pitch_accuracy, 0.113, "pitch accuracy");
    assert_angle_deg(p.heading_accuracy, 0.267, "heading accuracy");
    assert_eq!(p.aiding.as_deref(), Some("1"));
    assert_eq!(p.imu.as_deref(), Some("0"));
}

// Criterion 12: PASHR fields.
#[test]
fn pashr_fields() {
    let with =
        |index: usize, text: &str| parse_body(&body("PASHR", &PASHR_FIELDS, &[(index, text)]));
    assert_angle_deg(
        pashr(&body("PASHR", &PASHR_FIELDS, &[(1, "360")])).heading,
        0.0,
        "north",
    );
    assert_eq!(
        with(1, "360.1"),
        Err(ParseError::OutOfRange(Field::Heading))
    );
    assert_eq!(with(1, "-1"), Err(ParseError::OutOfRange(Field::Heading)));
    assert_eq!(with(1, "x"), Err(ParseError::InvalidNumber(Field::Heading)));
    for bad in ["t", "M", "TT"] {
        assert_eq!(
            with(2, bad),
            Err(ParseError::InvalidUnit(Field::Heading)),
            "{bad:?}"
        );
    }
    // A missing unit is an error only when the heading is present.
    assert_eq!(with(2, ""), Err(ParseError::InvalidUnit(Field::Heading)));
    assert_eq!(
        pashr(&body("PASHR", &PASHR_FIELDS, &[(1, ""), (2, "")])).heading,
        None
    );
    // Roll and pitch: -180 to 180.
    for (index, field) in [(3, Field::Roll), (4, Field::Pitch)] {
        assert_eq!(with(index, "180.1"), Err(ParseError::OutOfRange(field)));
        assert_eq!(with(index, "-180.1"), Err(ParseError::OutOfRange(field)));
        assert_eq!(with(index, "x"), Err(ParseError::InvalidNumber(field)));
    }
    assert_angle_deg(
        pashr(&body("PASHR", &PASHR_FIELDS, &[(3, "-180")])).roll,
        -180.0,
        "roll",
    );
    assert_angle_deg(
        pashr(&body("PASHR", &PASHR_FIELDS, &[(4, "180")])).pitch,
        180.0,
        "pitch",
    );
    assert_eq!(
        pashr(&body("PASHR", &PASHR_FIELDS, &[(5, "-3.5")])).heave,
        Some(-3.5)
    );
    assert_eq!(with(5, "x"), Err(ParseError::InvalidNumber(Field::Heave)));
    for (index, field) in [
        (6, Field::Accuracy),
        (7, Field::Accuracy),
        (8, Field::Accuracy),
    ] {
        assert_eq!(with(index, "-0.1"), Err(ParseError::OutOfRange(field)));
        assert_eq!(with(index, "x"), Err(ParseError::InvalidNumber(field)));
    }
    // The flags: one letter or digit, kept as sent.
    for index in [9, 10] {
        for good in ["0", "9", "A", "z"] {
            let p = pashr(&body("PASHR", &PASHR_FIELDS, &[(index, good)]));
            let flag = if index == 9 { p.aiding } else { p.imu };
            assert_eq!(flag.as_deref(), Some(good));
        }
        for bad in ["ab", "-", " ", "\u{1}"] {
            assert_eq!(
                with(index, bad),
                Err(ParseError::InvalidIndicator(Field::Status)),
                "{index} {bad:?}"
            );
        }
    }
    // Each empty field is absent alone.
    let p = pashr(&body("PASHR", &PASHR_FIELDS, &[(0, "")]));
    assert_eq!(p.time, None);
    assert!(p.heading.is_some() && p.roll.is_some());
}

// --- SPEC-0019 (the AIS sentence layer: VDM and VDO) -------------------------------------------

fn vdm(body: &str) -> Vdm {
    match parse_body(body) {
        Ok(Sentence::Vdm(v)) => v,
        other => panic!("expected a VDM or VDO from {body}, got {other:?}"),
    }
}

// Criteria 1 and 2: the public example, and VDO.
#[test]
fn vdm_example() {
    // gpsd's sample, the example of SPEC-0002, with its own checksum.
    let v = match parse("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C") {
        Ok(Sentence::Vdm(v)) => v,
        other => panic!("expected a VDM, got {other:?}"),
    };
    assert_eq!(v.talker.as_str(), "AI");
    assert!(!v.own);
    assert_eq!((v.total_sentences, v.number), (1, 1));
    assert_eq!(v.sequence, None);
    assert_eq!(v.channel, Some(AisChannel::B));
    assert_eq!(v.payload, "177KQJ5000G?tO`K>RA1wUbN0TKH");
    assert_eq!(v.fill_bits, 0);
    // Every field present.
    let full = vdm(VDM);
    assert_eq!((full.total_sentences, full.number), (2, 1));
    assert_eq!(full.sequence, Some(3));
    assert_eq!(full.channel, Some(AisChannel::A));
    assert_eq!(full.payload.len(), 60);
    assert_eq!(full.fill_bits, 0);
    let last = vdm("AIVDM,2,2,3,A,88888888880,2");
    assert_eq!(
        (last.total_sentences, last.number, last.fill_bits),
        (2, 2, 2)
    );
}

#[test]
fn vdo_is_the_own_ship_and_talkers_vary() {
    let own = vdm(VDO);
    assert!(own.own);
    assert_eq!(own.talker.as_str(), "AI");
    assert_eq!(parse_body(VDO).expect("decodes").sentence_type(), "VDO");
    assert_eq!(parse_body(VDM).expect("decodes").sentence_type(), "VDM");
    for talker in ["BS", "SA", "AB", "AD", "AN", "AR", "AX"] {
        let text = format!("{talker}VDM,1,1,,A,15MwkT1P37G?fl0EJbR0OwT0@MS,0");
        let v = vdm(&text);
        assert_eq!(v.talker.as_str(), talker);
        assert!(!v.own);
        assert_eq!(parse_body(&text).expect("decodes").talker(), talker);
    }
}

// Criterion 3: the field rules.
#[test]
fn vdm_fields() {
    let with = |index: usize, text: &str| parse_body(&body("AIVDM", &VDM_FIELDS, &[(index, text)]));
    // Total 1 to 9; number 1 to the total.
    for total in ["0", "10", "", "x"] {
        assert!(with(0, total).is_err(), "total {total:?}");
    }
    assert_eq!(with(0, "0"), Err(ParseError::OutOfRange(Field::Total)));
    assert_eq!(with(0, "10"), Err(ParseError::OutOfRange(Field::Total)));
    assert_eq!(with(0, "9").map(|_| ()), Ok(()));
    assert_eq!(with(1, "0"), Err(ParseError::OutOfRange(Field::Number)));
    assert_eq!(with(1, "3"), Err(ParseError::OutOfRange(Field::Number)));
    assert_eq!(
        with(1, "").map(|_| ()),
        Err(ParseError::OutOfRange(Field::Number))
    );
    assert_eq!(with(1, "2").map(|_| ()), Ok(()));
    // Sequence id: empty or one digit.
    assert_eq!(vdm(&body("AIVDM", &VDM_FIELDS, &[(2, "")])).sequence, None);
    for digit in 0..=9u8 {
        assert_eq!(
            vdm(&body("AIVDM", &VDM_FIELDS, &[(2, &digit.to_string())])).sequence,
            Some(digit)
        );
    }
    assert_eq!(with(2, "10"), Err(ParseError::OutOfRange(Field::Sequence)));
    assert_eq!(
        with(2, "x"),
        Err(ParseError::InvalidNumber(Field::Sequence))
    );
    assert_eq!(
        with(2, "-1"),
        Err(ParseError::InvalidNumber(Field::Sequence))
    );
    // Channel.
    for (text, channel) in [
        ("A", Some(AisChannel::A)),
        ("B", Some(AisChannel::B)),
        ("1", Some(AisChannel::One)),
        ("2", Some(AisChannel::Two)),
        ("", None),
    ] {
        assert_eq!(
            vdm(&body("AIVDM", &VDM_FIELDS, &[(3, text)])).channel,
            channel,
            "{text:?}"
        );
    }
    for bad in ["C", "a", "3", "AB", "0"] {
        assert_eq!(
            with(3, bad),
            Err(ParseError::InvalidIndicator(Field::Channel)),
            "{bad:?}"
        );
    }
    // Fill bits 0 to 5.
    for fill in 0..=5u8 {
        assert_eq!(
            vdm(&body("AIVDM", &VDM_FIELDS, &[(5, &fill.to_string())])).fill_bits,
            fill
        );
    }
    assert_eq!(with(5, "6"), Err(ParseError::OutOfRange(Field::FillBits)));
    assert_eq!(with(5, ""), Err(ParseError::OutOfRange(Field::FillBits)));
    assert_eq!(
        with(5, "x"),
        Err(ParseError::InvalidNumber(Field::FillBits))
    );
}

#[test]
fn vdm_payload_alphabet_and_field_count() {
    let with = |text: &str| parse_body(&body("AIVDM", &VDM_FIELDS, &[(4, text)]));
    assert_eq!(
        vdm(&body("AIVDM", &VDM_FIELDS, &[(4, "0W`w")])).payload,
        "0W`w"
    );
    assert_eq!(with(""), Err(ParseError::OutOfRange(Field::Payload)));
    for bad in ["X", "Y", "_", "x", "a b", "1\u{1}", "~"] {
        assert_eq!(
            with(bad),
            Err(ParseError::InvalidIndicator(Field::Payload)),
            "{bad:?}"
        );
    }
    for ok in ["0", "9", ":", "@", "W", "`", "a", "w"] {
        assert!(with(ok).is_ok(), "{ok:?}");
    }
    // The count is six.
    assert_eq!(
        parse_body("AIVDM,1,1,,B,15MwkT1P37G?fl0EJbR0OwT0@MS"),
        Err(ParseError::FieldCount { found: 5 })
    );
    assert_eq!(
        parse_body("AIVDM,1,1,,B,15MwkT1P37G?fl0EJbR0OwT0@MS,0,0"),
        Err(ParseError::FieldCount { found: 7 })
    );
}

// Criterion 4: a multi-sentence message without a sequence id still decodes here.
#[test]
fn vdm_without_a_sequence_id_decodes() {
    let v = vdm("AIVDM,2,1,,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0");
    assert_eq!((v.total_sentences, v.number, v.sequence), (2, 1, None));
}

// --- SPEC-0034 (DSC and DSE) --------------------------------------------------------------------

fn dsc(body: &str) -> crate::nmea0183::dsc::Dsc {
    match parse_body(body) {
        Ok(Sentence::Dsc(d)) => d,
        other => panic!("expected a DSC from {body}, got {other:?}"),
    }
}

fn dse(body: &str) -> crate::nmea0183::dsc::Dse {
    match parse_body(body) {
        Ok(Sentence::Dse(d)) => d,
        other => panic!("expected a DSE from {body}, got {other:?}"),
    }
}

// Criteria 8 and 9: the field count and the address.
#[test]
fn dsc_fields() {
    let d = dsc(DSC);
    assert_eq!(d.talker.as_str(), "CD");
    assert_eq!(d.format_code, Some(12));
    assert_eq!(d.address.as_deref(), Some("3380400790"));
    assert_eq!(d.category_code, Some(12));
    assert_eq!(d.first_code, Some(6));
    assert_eq!(d.second_code, Some(0));
    assert_eq!(d.position_field.as_deref(), Some("1423108312"));
    assert_eq!(d.time_field.as_deref(), Some("2019"));
    assert!(d.expansion);

    // Fewer fields decode, with the rest absent; one more than eleven does not.
    let short = dsc("CDDSC,12,3380400790,12,06");
    assert_eq!(short.first_code, Some(6));
    assert!(short.position_field.is_none() && short.end_of_sequence.is_none() && !short.expansion);
    assert_eq!(
        parse_body("CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E,X"),
        Err(ParseError::FieldCount { found: 12 })
    );

    // The address: 9 or 10 digits, else an error.
    assert!(dsc("CDDSC,12,338040079,12").address.is_some());
    for bad in ["33804007", "33804007900", "33804007x0", " 338040079"] {
        assert_eq!(
            parse_body(&format!("CDDSC,12,{bad},12")),
            Err(ParseError::InvalidNumber(Field::DscAddress)),
            "{bad:?}"
        );
    }
    assert_eq!(
        parse_body("CDDSC,12,3380400790,12,06,00,1423108312,2019,12345,,S,E"),
        Err(ParseError::InvalidNumber(Field::DscAddress))
    );
}

// Criterion 7 as the parser applies it: codes are two digits, letters are the ones that may be sent.
#[test]
fn dsc_codes_and_indicators_are_checked() {
    for (index, field) in [
        (0, Field::DscFormat),
        (2, Field::DscCode),
        (3, Field::DscCode),
        (4, Field::DscCode),
        (8, Field::DscCode),
    ] {
        for bad in ["1", "123", "x1", "-1", "1 "] {
            let body = body("CDDSC", &DSC_FIELDS, &[(index, bad)]);
            assert_eq!(
                parse_body(&body),
                Err(ParseError::InvalidNumber(field)),
                "field {index} = {bad:?}"
            );
        }
    }
    for bad in ["X", "r", "RR", "1"] {
        assert_eq!(
            parse_body(&body("CDDSC", &DSC_FIELDS, &[(9, bad)])),
            Err(ParseError::InvalidIndicator(Field::DscEnd)),
            "{bad:?}"
        );
    }
    for bad in ["e", "EE", "S"] {
        assert_eq!(
            parse_body(&body("CDDSC", &DSC_FIELDS, &[(10, bad)])),
            Err(ParseError::InvalidIndicator(Field::DscExpansion)),
            "{bad:?}"
        );
    }
    // Any two digits are a code, named or not.
    assert_eq!(
        dsc(&body("CDDSC", &DSC_FIELDS, &[(0, "99")])).format_code,
        Some(99)
    );
}

// Criteria 11 and 13: the DSE.
#[test]
fn dse_fields() {
    let d = dse(DSE);
    assert_eq!(d.talker.as_str(), "CD");
    assert_eq!((d.total, d.number, d.flag), (1, 1, Some('A')));
    assert_eq!(d.address.as_deref(), Some("3380400790"));
    assert_eq!(d.sets.len(), 1);
    assert_eq!(d.sets[0].code, Some(0));
    assert_eq!(d.sets[0].data.as_deref(), Some("45894494"));

    // Counts 1 to 9, the number not above the count.
    assert_eq!(
        parse_body("CDDSE,0,1,A,3380400790"),
        Err(ParseError::OutOfRange(Field::Total))
    );
    assert_eq!(
        parse_body("CDDSE,10,1,A,3380400790"),
        Err(ParseError::OutOfRange(Field::Total))
    );
    assert_eq!(
        parse_body("CDDSE,2,3,A,3380400790"),
        Err(ParseError::OutOfRange(Field::Number))
    );
    // The flag is one upper-case letter; the address is 9 or 10 digits.
    for bad in ["a", "AA", "1"] {
        assert_eq!(
            parse_body(&format!("CDDSE,1,1,{bad},3380400790")),
            Err(ParseError::InvalidIndicator(Field::DseFlag)),
            "{bad:?}"
        );
    }
    assert_eq!(
        parse_body("CDDSE,1,1,A,12345"),
        Err(ParseError::InvalidNumber(Field::DscAddress))
    );
    // Data sets: up to eight pairs; a code that is not two digits is an error; a lone code has no data.
    let eight = format!("CDDSE,1,1,A,3380400790{}", ",01,x".repeat(8));
    assert_eq!(dse(&eight).sets.len(), 8);
    assert_eq!(
        parse_body(&format!("CDDSE,1,1,A,3380400790{}", ",01,x".repeat(9))),
        Err(ParseError::FieldCount { found: 22 })
    );
    assert_eq!(
        parse_body("CDDSE,1,1,A,3380400790,7,45894494"),
        Err(ParseError::InvalidNumber(Field::DscCode))
    );
    let lone = dse("CDDSE,1,1,A,3380400790,00");
    assert_eq!(lone.sets[0].code, Some(0));
    assert!(lone.sets[0].data.is_none());
}

// SPEC-0009 criterion 15.
#[test]
fn a_void_mwv_keeps_its_reference() {
    for (body, reference) in [
        ("WIMWV,,R,,N,V", Some(WindReference::Relative)),
        ("WIMWV,045.0,T,12.5,N,V", Some(WindReference::Theoretical)),
        ("WIMWV,,,,,V", None),
        ("WIMWV,,X,,,V", None),
    ] {
        let m = mwv(body);
        assert_eq!(m.status, Validity::Void, "{body}");
        assert_eq!(m.void_reference, reference, "{body}");
    }
    assert_eq!(mwv(MWV).void_reference, None, "a valid sentence");
}

// SPEC-0010 criterion 4: an invalid rudder is not the same as no rudder.
#[test]
fn rsa_says_which_rudder_is_invalid() {
    for (body, starboard_void, port_void) in [
        ("ERRSA,-5.0,V,3.5,A", true, false),
        ("ERRSA,,V,,", true, false),
        ("ERRSA,-5.0,,,", true, false),
        ("ERRSA,-5.0,A,3.5,V", false, true),
        ("ERRSA,-5.0,A,,", false, false),
        ("ERRSA,,A,3.5,A", false, false),
        ("ERRSA,,,,", false, false),
    ] {
        let r = rsa(body);
        assert_eq!(
            (r.starboard_void, r.port_void),
            (starboard_void, port_void),
            "{body}"
        );
    }
}

// SPEC-0013: APB's fifteenth field is the mode indicator of NMEA 2.3.
#[test]
fn apb_mode_indicator() {
    let without = apb(APB);
    assert_eq!(valid(&without.status).mode, None);
    for (letter, mode) in [
        ("A", PositionMode::Autonomous),
        ("D", PositionMode::Differential),
    ] {
        let with = apb(&format!("{APB},{letter}"));
        assert_eq!(valid(&with.status).mode, Some(mode), "{letter}");
    }
    assert_eq!(valid(&apb(&format!("{APB},")).status).mode, None);
    for letter in ["N", "E", "M", "S", "X"] {
        assert_eq!(
            apb(&format!("{APB},{letter}")).status,
            Validity::Void,
            "{letter}"
        );
    }
    assert!(matches!(
        parse_body(&format!("{APB},A,A")),
        Err(ParseError::FieldCount { .. })
    ));
}

// SPEC-0012: the absolute humidity, a percentage as sent, is a ratio here.
#[test]
fn mda_absolute_humidity() {
    let ratio = |value: &str| mda_ok(&[(9, value)]).absolute_humidity;
    assert_close(ratio("8.5").expect("humidity"), 0.085, 1e-12, "8.5 %");
    assert_eq!(ratio(""), None);
    assert_eq!(
        mda_with(&[(9, "-1")]),
        Err(ParseError::OutOfRange(Field::Humidity))
    );
    assert_eq!(
        mda_with(&[(9, "100.1")]),
        Err(ParseError::OutOfRange(Field::Humidity))
    );
}

// What the gpsd recordings showed real receivers to send.

#[test]
fn rmc_unknown_variation_is_absent() {
    let g = rmc(&body("GPRMC", &RMC_FIELDS, &[(9, "999.9000"), (10, "E")]));
    assert_eq!(rmc_data(&g).magnetic_variation, None);
    assert!(rmc_data(&g).position.is_some());
}

#[test]
fn rmc_zero_variation_with_the_direction_left_out() {
    let cut = |status: &str, mode: &str| {
        rmc(&format!(
            "GPRMC,212614.879,{status},4839.9488,N,00214.8863,E,0.56,344.41,181207,0,{mode}"
        ))
    };
    let live = cut("A", "A");
    assert_eq!(rmc_data(&live).magnetic_variation, None);
    assert_eq!(rmc_data(&live).mode, Some(PositionMode::Autonomous));
    // The letter is the mode, so a mode that is not live still voids the sentence.
    for mode in ["N", "S", "M"] {
        assert_eq!(cut("A", mode).status, Validity::Void, "{mode}");
    }
    // `E` is the direction: an ordinary RMC of eleven fields, live, with a variation of zero.
    let east = cut("A", "E");
    assert!(rmc_data(&east).position.is_some());
    assert_eq!(rmc_data(&east).mode, None);
    assert!(rmc_data(&east).magnetic_variation.is_some());
    // Only a zero: any other value with a wrong direction stays an error.
    assert_eq!(
        parse_body("GPRMC,212614,A,4839.9488,N,00214.8863,E,0.56,344.41,181207,3.0,A"),
        Err(ParseError::InvalidHemisphere(Field::MagneticVariation))
    );
    assert_eq!(
        parse_body("GPRMC,212614,A,4839.9488,N,00214.8863,E,0.56,344.41,181207,0,X"),
        Err(ParseError::InvalidHemisphere(Field::MagneticVariation))
    );
}

#[test]
fn gga_without_the_station_or_with_a_field_of_its_own() {
    let whole = parse_body(GGA).expect("GGA");
    assert_eq!(parse_body(&GGA[..GGA.len() - 1]), Ok(whole.clone()));
    for extra in ["", "4.9"] {
        assert_eq!(parse_body(&format!("{GGA},{extra}")), Ok(whole.clone()));
    }
}

#[test]
fn gsa_with_24_satellite_slots() {
    let mut fields = vec!["A", "3"];
    fields.extend(["23", "13", "07", "25"]);
    fields.resize(2 + 23, "");
    fields.extend(["31", "09.2", "07.2", "05.7"]);
    let g = gsa(&format!("GPGSA,{}", fields.join(",")));
    assert_eq!(g.satellites, vec![23, 13, 7, 25, 31]);
    assert_eq!((g.pdop, g.hdop, g.vdop), (Some(9.2), Some(7.2), Some(5.7)));
    assert_eq!(g.system_id, None);
    fields.pop();
    assert_eq!(
        parse_body(&format!("GPGSA,{}", fields.join(","))),
        Err(ParseError::FieldCount { found: 28 })
    );
}

#[test]
fn zda_local_zone_with_a_plus_sign() {
    assert_eq!(zda_zone("+00", "00"), Ok(Some(0)));
    assert_eq!(zda_zone("+05", "30"), Ok(Some(330)));
}

#[test]
fn gst_negative_orientation_is_the_same_axis() {
    let g = gst(&body("GPGST", &GST_FIELDS, &[(4, "-1.1")]));
    assert_angle_deg(g.orientation, 358.9, "-1.1");
}

#[test]
fn pashr_other_messages_are_not_decoded_rather_than_wrong() {
    for text in ["PASHR,XMG,12,Solution valid", "PASHR,SAT,03,28,139,38,46,U"] {
        match parse_body(text) {
            Ok(Sentence::Unsupported(u)) => assert_eq!(u.sentence_type, "ASHR"),
            other => panic!("{text}: {other:?}"),
        }
    }
}

#[test]
fn vhw_speed_cut_off_instead_of_rounded() {
    let speed =
        |knots: &str, kmh: &str| parse_body(&format!("SDVHW,234.8,T,233.4,M,{knots},N,{kmh},K"));
    for (knots, kmh) in [("6.4", "12.0"), ("6.5", "12.2")] {
        assert!(speed(knots, kmh).is_ok(), "{knots} {kmh}");
    }
    assert_eq!(speed("6.4", "12.2"), Err(ParseError::InconsistentSpeed));
}

// --- SPEC-0068, criterion 7: the age and the station of a GGA ------------------------------------------

#[test]
fn a_gga_has_a_differential_age_and_station_that_never_reject_it() {
    let with = |age, station| {
        let g = gga(&body("GPGGA", &GGA_FIELDS, &[(12, age), (13, station)]));
        assert!(g.position.is_some());
        (g.differential_age, g.differential_station)
    };
    assert_eq!(with("2.5", "0120"), (Some(2.5), Some(120)));
    assert_eq!(with("0", "0"), (Some(0.0), Some(0)));
    assert_eq!(with("", ""), (None, None));
    assert_eq!(with("", "0000"), (None, Some(0)));
    assert_eq!(with("2.5", "4095"), (Some(2.5), Some(4095)));
    for age in ["x", "-1", "1e3", "NaN"] {
        assert_eq!(with(age, "0120"), (None, Some(120)), "{age}");
    }
    for station in ["99999", "4096", "x", "-1", "+1"] {
        assert_eq!(with("2.5", station), (Some(2.5), None), "{station}");
    }
    // Thirteen fields: the station is left out.
    let short = gga(&GGA[..GGA.len() - 1]);
    assert_eq!(
        (short.differential_age, short.differential_station),
        (None, None)
    );
}

// --- SPEC-0118 (DTM, VBW, TTM, TLL, TLB) --------------------------------------------------------

fn dtm(body: &str) -> Dtm {
    match parse_body(body) {
        Ok(Sentence::Dtm(d)) => d,
        other => panic!("expected a DTM from {body}, got {other:?}"),
    }
}

fn vbw(body: &str) -> Vbw {
    match parse_body(body) {
        Ok(Sentence::Vbw(v)) => v,
        other => panic!("expected a VBW from {body}, got {other:?}"),
    }
}

fn ttm(body: &str) -> Ttm {
    match parse_body(body) {
        Ok(Sentence::Ttm(t)) => t,
        other => panic!("expected a TTM from {body}, got {other:?}"),
    }
}

fn tll(body: &str) -> Tll {
    match parse_body(body) {
        Ok(Sentence::Tll(t)) => t,
        other => panic!("expected a TLL from {body}, got {other:?}"),
    }
}

fn near(actual: Option<f64>, expected: f64) {
    let value = actual.unwrap_or_else(|| panic!("absent, expected {expected}"));
    assert!((value - expected).abs() < 1e-9, "not {expected}");
}

fn degrees(angle: Option<Angle>) -> Option<f64> {
    angle.map(Angle::degrees)
}

#[test]
fn dtm_reads_the_datum_and_its_offsets() {
    let d = dtm(DTM);
    assert_eq!(d.talker.as_str(), "GP");
    assert_eq!(d.local_datum.as_deref(), Some("999"));
    assert_eq!(d.subdivision.as_deref(), Some("CH95"));
    // Minutes of arc.
    near(degrees(d.latitude_offset), 0.08 / 60.0);
    near(degrees(d.longitude_offset), 0.07 / 60.0);
    near(d.altitude_offset, -47.7);
    assert_eq!(d.reference_datum.as_deref(), Some("W84"));

    let south_west = dtm("GPDTM,W84,,00.1200,S,12.0000,W,100,W84");
    near(degrees(south_west.latitude_offset), -0.12 / 60.0);
    near(degrees(south_west.longitude_offset), -12.0 / 60.0);
    assert_eq!(south_west.subdivision, None);
}

#[test]
fn dtm_of_two_fields_names_the_datum() {
    let d = dtm(DTM_SHORT);
    assert_eq!(d.local_datum.as_deref(), Some("W84"));
    assert_eq!(d.subdivision.as_deref(), Some("C"));
    assert_eq!(d.latitude_offset, None);
    assert_eq!(d.reference_datum, None);
    for body in ["GPDTM,W84", "GPDTM,W84,,0,N", "GPDTM,W84,,0,N,0,E,0"] {
        assert!(
            matches!(parse_body(body), Err(ParseError::FieldCount { .. })),
            "{body}"
        );
    }
}

#[test]
fn dtm_rejects_an_offset_it_cannot_trust() {
    let cases = [
        (
            "GPDTM,999,,-1,N,0,E,0,W84",
            ParseError::OutOfRange(Field::Latitude),
        ),
        (
            "GPDTM,999,,5401,N,0,E,0,W84",
            ParseError::OutOfRange(Field::Latitude),
        ),
        (
            "GPDTM,999,,0,N,10801,E,0,W84",
            ParseError::OutOfRange(Field::Longitude),
        ),
        (
            "GPDTM,999,,1,,0,E,0,W84",
            ParseError::InvalidHemisphere(Field::Latitude),
        ),
        (
            "GPDTM,999,,0,N,1,N,0,W84",
            ParseError::InvalidHemisphere(Field::Longitude),
        ),
    ];
    for (body, error) in cases {
        assert_eq!(parse_body(body), Err(error), "{body}");
    }
}

#[test]
fn vbw_speeds_are_metres_per_second_and_signed() {
    let v = vbw(VBW_FULL);
    near(v.water_longitudinal, 5.1 * KNOT);
    near(v.water_transverse, -0.2 * KNOT);
    near(v.ground_longitudinal, 5.4 * KNOT);
    near(v.ground_transverse, 0.3 * KNOT);
    near(v.stern_water_transverse, -0.1 * KNOT);
    near(v.stern_ground_transverse, 0.2 * KNOT);
    let short = vbw(VBW);
    assert_eq!(short.stern_water_transverse, None);
    assert_eq!(short.stern_ground_transverse, None);
}

#[test]
fn vbw_speed_without_a_valid_status_is_absent() {
    let v = vbw("VMVBW,-7.1,0.1,A,1.0,1.0,V,2.0,,3.0,V");
    near(v.water_longitudinal, -7.1 * KNOT);
    assert_eq!((v.ground_longitudinal, v.ground_transverse), (None, None));
    assert_eq!(v.stern_water_transverse, None);
    assert_eq!(v.stern_ground_transverse, None);
}

#[test]
fn vbw_field_count() {
    for count in [7, 8, 9] {
        let body = format!("VMVBW,{}", VBW_FIELDS[..count].join(","));
        assert_eq!(
            parse_body(&body),
            Err(ParseError::FieldCount { found: count }),
            "{body}"
        );
    }
}

#[test]
fn ttm_reads_a_tracked_target() {
    let t = ttm(TTM);
    assert_eq!(t.number, Some(2));
    near(t.distance, 1.43 * 1852.0);
    let bearing = t.bearing.expect("a bearing");
    assert_eq!(bearing.reference, TargetReference::True);
    near(Some(bearing.angle.degrees()), 170.5);
    near(t.speed, 0.16 * KNOT);
    near(t.course.map(|c| c.angle.degrees()), 264.4);
    near(t.cpa, 1.42 * 1852.0);
    near(t.time_to_cpa, 36.9 * 60.0);
    assert_eq!(t.name.as_deref(), Some("test"));
    assert_eq!(t.status, Some(TargetStatus::Tracking));
    assert!(t.reference_target);
    assert_eq!(t.time, clock(2, 9, 15.0));
    assert_eq!(t.acquisition, Some(Acquisition::Manual));

    // go-nmea's example: a relative bearing, a CPA already passed, no time.
    let t = ttm("RATTM,02,1.43,170.5,R,0.16,264.4,T,1.42,-3,N,,L,,,A");
    assert_eq!(
        t.bearing.map(|b| b.reference),
        Some(TargetReference::Relative)
    );
    near(t.time_to_cpa, -180.0);
    assert_eq!(t.status, Some(TargetStatus::Lost));
    assert!(!t.reference_target);
    // Before NMEA 3 there is neither time nor acquisition.
    let old = ttm("RATTM,02,1.43,170.5,T,0.16,264.4,T,1.42,36.9,N,,Q,");
    assert_eq!(old.status, Some(TargetStatus::Acquiring));
    assert_eq!((old.time, old.acquisition), (None, None));
    assert_eq!(
        ttm("RATTM,,,,,,,,,,,,,,,R").acquisition,
        Some(Acquisition::Reported)
    );
}

#[test]
fn ttm_units_convert_distances_and_speed() {
    let with = |unit: &str| ttm(&format!("RATTM,1,2,,,3,,,4,,{unit},,,,,"));
    for (unit, metres, speed) in [
        ("K", 1000.0, 1.0 / 3.6),
        ("N", 1852.0, KNOT),
        ("S", 1609.344, 1609.344 / 3600.0),
    ] {
        let t = with(unit);
        near(t.distance, 2.0 * metres);
        near(t.speed, 3.0 * speed);
        near(t.cpa, 4.0 * metres);
    }
    let t = with("");
    assert_eq!((t.distance, t.speed, t.cpa), (None, None, None));
    assert_eq!(
        parse_body("RATTM,1,2,,,3,,,4,,M,,,,,"),
        Err(ParseError::InvalidUnit(Field::Distance))
    );
}

#[test]
fn ttm_angle_without_a_reference_is_absent() {
    let t = ttm("RATTM,1,2,90,,3,180,,4,,N,,,,,");
    assert_eq!((t.bearing, t.course), (None, None));
    assert_eq!(
        parse_body("RATTM,1,2,90,M,3,180,T,4,,N,,,,,"),
        Err(ParseError::InvalidIndicator(Field::BearingReference))
    );
}

#[test]
fn tll_reads_the_target_position() {
    let t = tll(TLL);
    assert_eq!(t.number, Some(1));
    let position = t.position.expect("a position");
    near(Some(position.latitude_degrees()), 36.0 + 46.54266 / 60.0);
    near(Some(position.longitude_degrees()), -(2.0 + 35.37778 / 60.0));
    assert_eq!(t.name.as_deref(), Some("test"));
    assert_eq!(t.time, clock(2, 9, 15.0));
    assert_eq!(t.status, Some(TargetStatus::Lost));
    assert!(t.reference_target);
    let half = tll("RATLL,,3647.422,N,,,,,,");
    assert_eq!((half.number, half.position), (None, None));
}

#[test]
fn tlb_reads_every_pair() {
    let targets = |body: &str| match parse_body(body) {
        Ok(Sentence::Tlb(t)) => t
            .targets
            .into_iter()
            .map(|x| (x.number, x.label))
            .collect::<Vec<_>>(),
        other => panic!("expected a TLB from {body}, got {other:?}"),
    };
    assert_eq!(
        targets("RATLB,1,XXX,,,2.0,YYY,,"),
        [
            (Some(1), Some("XXX".to_string())),
            (Some(2), Some("YYY".to_string()))
        ]
    );
    assert_eq!(
        parse_body("RATLB,1,XXX,2"),
        Err(ParseError::FieldCount { found: 3 })
    );
}

#[test]
fn target_numbers_stop_at_1023() {
    assert_eq!(tll("RATLL,1023,,,,,,,,").number, Some(1023));
    assert_eq!(ttm("RATTM,1023,,,,,,,,,,,,,,").number, Some(1023));
    for body in [
        "RATTM,1024,,,,,,,,,,,,,,",
        "RATLB,1024,A",
        "RATLL,70000,,,,,,,,",
    ] {
        assert_eq!(
            parse_body(body),
            Err(ParseError::OutOfRange(Field::TargetNumber)),
            "{body}"
        );
    }
}

#[test]
fn ttm_rejects_negative_amounts() {
    for (body, field) in [
        ("RATTM,1,-2,,,,,,,,N,,,,,", Field::Distance),
        ("RATTM,1,,,,-3,,,,,N,,,,,", Field::Speed),
        ("RATTM,1,,,,,,,-4,,N,,,,,", Field::Range),
    ] {
        assert_eq!(
            parse_body(body),
            Err(ParseError::OutOfRange(field)),
            "{body}"
        );
    }
}

mod alert;
mod loran;
mod older;
mod radio;
mod seatalk;
mod steering;
mod trawl;
mod vendor;
