/* "Tools" screen for ALIENTEK T90 stock firmware V217.
 * Replaces the 16.Ver Info screen handler. Pages: Version, Level, Debug.
 * Calls existing firmware routines at their absolute addresses (fw.S). */
#include <stdint.h>

/* Firmware routines: their addresses are set in fw.S, so calls are plain `bl`. */
void fill_rect(int x, int y, int w, int h, int color);
void draw_text(int x, int y, const char *s, const void *font, int fg, int bg);
void draw_textc(int x, int y, int w, const char *s, const void *font, int fg, int bg);
int fw_sprintf(char *buf, const char *fmt, ...);
int key_a(void);
int key_b(void);
void keymode_a(int);
void keymode_b(int);
void set_state(int);

#define FONT6x8   ((const void *)0x08017c74)
#define FONT8x16  ((const void *)0x08018720)

#define C_ORANGE 0xFC63
#define C_BLUE   0x04DC
#define C_PANEL  0x2945
#define C_GREY   0xC638
#define C_GREEN  0x07E0
#define C_RED    0xF800

#define SETTINGS (*(uint8_t **)0x20000030)   /* +0x53 = screen flipped, +4 = fw version */
#define HWCFG    (*(uint8_t **)0x20000028)   /* +8 = hardware version */
#define STATUS   ((uint8_t *)0x200002fc)
#define CTRL2    (*(uint8_t **)0x2000009c)   /* +4 raw tip ADC (float), +8 tip temp (float), +0xb8 target (float) */
#define VER_FMT  ((const char *)0x080168c8)
#define MODELS   ((const char *const *)0x0801742c)

int accel_read(int16_t *xyz);   /* raw QMA6100P x,y,z; 0 = ok */

/* State lives in the RAM of the stock Ver Info screen this code replaces
 * (0x20000086 flag byte + 0x20000088 counter word; nothing else uses them; zero at boot). */
#define ST_PAGE  (*(volatile uint8_t *)0x20000086)   /* 0 = not entered, 0xA0 | page */
#define ST_OFFX  (*(volatile int16_t *)0x20000088)
#define ST_OFFY  (*(volatile int16_t *)0x2000008a)
#define ST_ROT   (*(volatile uint8_t *)0x20000087)   /* screen orientation frozen while Level is open */
#define LCD_ROT  (*(volatile uint8_t *)0x20000123)   /* current display orientation */
void set_rot(int);

/* Heater control, as the home screen uses it. Mode (status +0x2A): 1 = heating, 3 = standby, 4/5 = off.
 * The stock sleep timer (status +0x30, reloaded from settings +0x10 on motion) keeps running in every screen. */
void heater_on(int);   /* enable/disable the heater output */
void set_target(int);
void set_mode(int);
#define SETPOINT    (*(int32_t *)(*(uint8_t **)0x20000034 + 4))

static float fabsf_(float v) { return v < 0 ? -v : v; }
static float atanf_(float z) { /* |z| <= 1, max error ~1e-5 rad */
  float z2 = z * z;
  return z * (0.9998660f + z2 * (-0.3302995f + z2 * (0.1801410f + z2 * (-0.0851330f + z2 * 0.0208351f))));
}
static int tilt10(float a, float b, float c) { /* tilt of axis a against gravity, in 0.1 degree */
  float h = __builtin_sqrtf(b * b + c * c), r;   /* h >= 0, so atan2(a, h) is within +-90 degrees */
  if (fabsf_(a) <= h) r = atanf_(a / h);
  else { r = 1.57079633f - atanf_(h / fabsf_(a)); if (a < 0) r = -r; }
  return (int)(r * 572.957795f);
}
static void fmt10(char *buf, const char *label, int v) {
  int s = v < 0; if (s) v = -v;
  fw_sprintf(buf, "%s%c%d.%d", label, s ? '-' : '+', v / 10, v % 10);
}
/* c: foreground colour, background in the upper 16 bits (0 = black) */
__attribute__((noinline)) static void text6(int x, int y, const char *s, unsigned c) { draw_text(x, y, s, FONT6x8, c & 0xffff, c >> 16); }
static int slen(const char *s) { int n = 0; while (s[n]) n++; return n; }
static int clampi(int v, int lo, int hi) { return v < lo ? lo : v > hi ? hi : v; }

static void header(const char *t) {
  fill_rect(0, 0, 160, 14, C_ORANGE);
  draw_textc(0, -2, 160, t, FONT8x16, 0, C_ORANGE);   /* the 16-px text cell ends inside the bar: straight edge */
}

__attribute__((noinline)) static void page_version(char *buf) {
  header("Version");
  uint8_t *st = SETTINGS;
  unsigned ver = *(uint16_t *)(st + 4);
  int hwv = *(int32_t *)(HWCFG + 8), hw = hwv == 13 ? 2 : 1;
  fw_sprintf(buf, VER_FMT, MODELS[STATUS[0x20] < 3 ? STATUS[0x20] : 0], hw, (ver % 100) / 10, ver % 10);
  draw_textc(0, 14, 160, buf, FONT8x16, C_BLUE, 0);
  fw_sprintf(buf, "HW %d Tools v5    next", hwv);
  text6(12, 32, buf, C_GREY);
  fill_rect(103, 31, 10, 9, C_ORANGE);   /* the A button as a key cap, in the gap before "next" */
  text6(105, 32, "A", (unsigned)C_ORANGE << 16);
}

__attribute__((noinline)) static void page_level(char *buf, int long_a) {   /* plumb: how far the tip is from straight down */
  int16_t v[3]; int32_t sum[3] = {0, 0, 0}, n = 0;
  for (int i = 0; i < 4; i++) { v[0] = v[1] = v[2] = 0; if (accel_read(v) == 0) { sum[0] += v[0]; sum[1] += v[1]; sum[2] += v[2]; n++; } }
  if (n == 0) { draw_textc(0, 12, 160, "No data", FONT8x16, C_RED, 0); return; }
  /* the axis carrying most of gravity is the iron's long axis when it points (nearly) down */
  int d = 0; for (int i = 1; i < 3; i++) if ((sum[i] < 0 ? -sum[i] : sum[i]) > (sum[d] < 0 ? -sum[d] : sum[d])) d = i;
  float g = (float)sum[d], p = (float)sum[d == 0 ? 1 : 0], q = (float)sum[d == 2 ? 1 : 2];
  int t1 = tilt10(p, g, q), t2 = tilt10(q, g, p);   /* t1: top leans right (+) / left, t2: top leans toward (+) / away from the viewer */
  if (long_a) { ST_OFFX = (int16_t)t1; ST_OFFY = (int16_t)t2; }
  t1 -= ST_OFFX; t2 -= ST_OFFY;
  int tot = (int)__builtin_sqrtf((float)(t1 * t1 + t2 * t2));
  int ok = tot < 5, col = ok ? C_GREEN : C_ORANGE;

  /* target: 40x40 box on the left, +-10 degrees full scale, centre = vertical.
   * The screen's x axis runs along the iron, so it is "up" when the tip points down, and y runs across it.
   * The dot is a bubble: it moves away from the side the top of the iron leans to (lean right: bubble left,
   * lean toward you: bubble up). Auto-rotation picks rotation 0 when the long axis reads positive; if the
   * screen was frozen the other way round, both directions turn over. */
  int s = (ST_ROT == (g > 0 ? 0 : 1)) ? 16 : -16;
  fill_rect(0, 0, 40, 40, C_PANEL);
  fill_rect(19, 2, 2, 36, C_GREY);
  fill_rect(2, 19, 36, 2, C_GREY);
  fill_rect(17 + clampi(t2, -100, 100) * s / 100, 17 - clampi(t1, -100, 100) * s / 100, 7, 7, col);

  fw_sprintf(buf, "Tilt %d.%d", tot / 10, tot % 10);
  draw_text(46, 2, buf, FONT8x16, col, 0);
  fill_rect(46 + 8 * slen(buf) + 1, 3, 3, 3, col);
  fmt10(buf, "A", t1); text6(46, 22, buf, C_GREY);
  fmt10(buf, "B", t2); text6(46, 31, buf, C_GREY);
  text6(88, 22, "hold A", C_GREY);
  text6(88, 31, "=zero", C_GREY);

  /* tip temperature (as the home screen shows it) and setpoint; orange while heating, grey when off/asleep */
  int on = CTRL2[2] && STATUS[0x2a] == 1;
  fw_sprintf(buf, "%d", *(int32_t *)(STATUS + 0x24));
  draw_text(128, 2, buf, FONT8x16, on ? C_ORANGE : C_GREY, 0);
  fw_sprintf(buf, on ? "S%d" : STATUS[0x2a] == 3 ? "Sleep" : "Off", (int)*(float *)(CTRL2 + 0xb8));
  text6(128, 22, buf, C_GREY);
}

__attribute__((noinline)) static void page_debug(char *buf) {
  uint8_t *c2 = CTRL2;
  int t10 = (int)(*(float *)(c2 + 8) * 10.0f);
  int tgt = (int)(*(float *)(c2 + 0xb8));
  int raw = (int)(*(float *)(c2 + 4));
  int ntc = *(int16_t *)(STATUS + 8);
  unsigned mv = *(uint16_t *)(STATUS + 0);
  int ma = *(int32_t *)(STATUS + 0x10);
  int duty = STATUS[0x28];
  int res = *(int32_t *)(STATUS + 0xc);
  unsigned flags = *(uint32_t *)(STATUS + 0x1c);
  int tneg = t10 < 0; if (tneg) t10 = -t10;
  fw_sprintf(buf, "Tip %s%d.%dC Set %dC", tneg ? "-" : "", t10 / 10, t10 % 10, tgt);
  text6(0, 0, buf, C_ORANGE);
  fw_sprintf(buf, "ADC %d CJ %dC", raw, ntc);
  text6(0, 8, buf, C_GREY);
  fw_sprintf(buf, "In %d.%02dV %d.%02dA", mv / 1000, (mv % 1000) / 10, ma / 1000, (ma % 1000) / 10);
  text6(0, 16, buf, C_GREY);
  fw_sprintf(buf, "PWM %d%% Tip %dmOhm", duty, res);
  text6(0, 24, buf, C_GREY);
  int16_t v[3] = {0, 0, 0}; accel_read(v);
  fw_sprintf(buf, "Flg %02X Acc %d %d %d", flags & 0xff, v[0], v[1], v[2]);
  text6(0, 32, buf, flags & 0x7f ? C_RED : C_BLUE);
}

void tools_screen(void) {
  char buf[48];
  int page = ST_PAGE;
  if ((page & 0xF0) != 0xA0 || (page & 0x0F) > 2) {
    ST_PAGE = page = 0xA0;
    keymode_a(2); keymode_b(2);
  }
  page &= 0x0F;
  int a = key_a(), b = key_b();
  if (SETTINGS[0x53]) { int t = a; a = b; b = t; }   /* same swap the stock screens do when flipped */
  if (b == 1 || b == 2) { ST_PAGE = 0; set_state(4); return; }
  if (a == 1) {
    page = (page + 1) % 3; ST_PAGE = 0xA0 | page;
    if (page == 1) {   /* entering Level: heat as on the home screen (wake from standby), restart the sleep timer */
      ST_ROT = LCD_ROT;
      if (STATUS[0x2a] == 3) { set_target(SETPOINT); set_mode(1); }
      *(int32_t *)(STATUS + 0x30) = *(int32_t *)(SETTINGS + 0x10);
    } else if (STATUS[0x2a] != 3) heater_on(0);   /* leaving it: off again, like the menu */
  }
  if (page == 1 && STATUS[0x2a] == 1) heater_on(1);   /* no-op while already on; the sleep timer can still turn it off */
  if (page == 1 && LCD_ROT != ST_ROT) { set_rot(ST_ROT); SETTINGS[0x53] = ST_ROT; }  /* keep Level upright as entered */

  fill_rect(0, 0, 160, 40, 0);
  if (page == 0) page_version(buf);
  else if (page == 1) page_level(buf, a == 2);
  else page_debug(buf);
}
