# The font of chart pictures

`NotoSans-Regular.ttf`, `NotoSans-Italic.ttf` and `NotoSans-Light.ttf` are Noto Sans (hinted) from
<https://github.com/notofonts/notofonts.github.io> at commit
`0a1451a5c3f2aa196656118fa9ef1195a2186d7a`, path `fonts/NotoSans/hinted/ttf/`, under the SIL Open
Font License 1.1 (`OFL.txt`, from `fonts/LICENSE` there). SHA-256:

- Regular: `478c558ea716033cd60c03438f628dfa75694dcf6b5f6d505a2f05fd2b4f3823`
- Italic: `467e3f89eeca4108bb8710a2b9e0cf2281ac56d5b0609211a83776d0505eecb5`
- Light: `8bf10e8d399c5b70554eb76fe2629899a1098f1a8acb599804b76c619845ce0c`

It is built into `chart-render` (ADR-0053), so that a picture has the same letters on every
machine.
