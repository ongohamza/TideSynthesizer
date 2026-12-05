/* Portable CLAP host probe for Tide: audits the param surface and the DSP effect
 * of every parameter. Built for both x86_64 Windows (MinGW) and x86_64 Linux (gcc).
 *
 *   ./tide-probe <plugin.clap|tide.clap.so> [--editor]
 *
 * Prints:
 *   PARAM <id> <min> <max> <default> <flags> <name>
 *   FRAME <0..6> <p1> <p2> <p3> <p4> <p5>   normalized partial amplitudes
 *   EFFECT <name> <rms_min> <rms_max> <rms_default> <delta> <VERDICT>
 */
#include <clap/entry.h>
#include <clap/ext/gui.h>
#include <clap/ext/params.h>
#include <clap/factory/plugin-factory.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include <windows.h>
static void *lib_open(const char *p) { return (void *)LoadLibraryA(p); }
static void *lib_sym(void *h, const char *s) { return (void *)GetProcAddress((HMODULE)h, s); }
static void lib_close(void *h) { FreeLibrary((HMODULE)h); }
#else
#include <dlfcn.h>
static void *lib_open(const char *p) { return dlopen(p, RTLD_NOW | RTLD_LOCAL); }
static void *lib_sym(void *h, const char *s) { return dlsym(h, s); }
static void lib_close(void *h) { dlclose(h); }
#endif

#define REQUIRE(x)                                                             \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "probe failed at line %d: %s\n", __LINE__, #x);          \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)

enum { BLOCK = 240, RATE = 48000, STEADY = 4800 };

static const clap_event_header_t *queued[128];
static unsigned count;
static uint32_t CLAP_ABI qsize(const clap_input_events_t *q) { return count; }
static const clap_event_header_t *CLAP_ABI qget(const clap_input_events_t *q,
                                                uint32_t i) { return queued[i]; }
static bool CLAP_ABI qpush(const clap_output_events_t *q, const clap_event_header_t *e) {
  (void)q; (void)e; return true;
}
static void CLAP_ABI noop(const clap_host_t *h) { (void)h; }
static bool CLAP_ABI gresize(const clap_host_t *h, uint32_t w, uint32_t ht) {
  (void)h; (void)w; (void)ht; return false;
}
static bool CLAP_ABI gshow(const clap_host_t *h) { (void)h; return false; }
static void CLAP_ABI gclosed(const clap_host_t *h, bool d) { (void)h; (void)d; }
static const clap_host_gui_t gui_host = {noop, gresize, gshow, gshow, gclosed};
static const void *CLAP_ABI qext(const clap_host_t *h, const char *id) {
  return strcmp(id, CLAP_EXT_GUI) == 0 ? &gui_host : NULL;
}
static const clap_host_t host = {CLAP_VERSION_INIT,
                                 NULL,
                                 "Tide param probe",
                                 "Tide",
                                 "",
                                 "1",
                                 qext,
                                 noop,
                                 noop,
                                 noop};

static const clap_plugin_t *p;
static const clap_plugin_params_t *params;
static float left[BLOCK], right[BLOCK];
static int64_t clock_frames;

static void block(void) {
  float *channels[] = {left, right};
  clap_audio_buffer_t audio = {.data32 = channels, .channel_count = 2};
  clap_input_events_t in = {NULL, qsize, qget};
  clap_output_events_t out = {NULL, qpush};
  clap_process_t process = {.steady_time = clock_frames,
                            .frames_count = BLOCK,
                            .audio_outputs = &audio,
                            .audio_outputs_count = 1,
                            .in_events = &in,
                            .out_events = &out};
  for (int i = 0; i < BLOCK; i++) left[i] = right[i] = NAN;
  REQUIRE(p->process(p, &process) != CLAP_PROCESS_ERROR);
  for (int i = 0; i < BLOCK; i++)
    REQUIRE(isfinite(left[i]) && isfinite(right[i]));
  clock_frames += BLOCK;
  count = 0;
}

static clap_event_note_t note(int type, int key, int time) {
  clap_event_note_t n = {
      .header = {sizeof(n), (uint32_t)time, CLAP_CORE_EVENT_SPACE_ID, type, 0},
      .note_id = key, .port_index = 0, .channel = 0, .key = key, .velocity = 1.0};
  return n;
}

static clap_event_param_value_t pevent(clap_id id, void *cookie, double v) {
  clap_event_param_value_t e = {
      .header = {sizeof(e), 0, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, 0},
      .param_id = id, .cookie = cookie, .note_id = -1, .port_index = -1,
      .channel = -1, .key = -1, .value = v};
  return e;
}

static double magnitude(const float *s, double hz) {
  double a = 0, b = 0;
  for (int i = 0; i < STEADY; i++) {
    double angle = 6.283185307179586 * hz * i / RATE;
    a += s[i] * sin(angle);
    b += s[i] * cos(angle);
  }
  return 2 * hypot(a, b) / STEADY;
}
static double rms(const float *s) {
  double e = 0;
  for (int i = 0; i < STEADY; i++) e += (double)s[i] * s[i];
  return sqrt(e / STEADY);
}

/* Settle the plugin into a steady held note, then measure. */
static int settle = 20;
static void measure(float *out, double *r, double *partials) {
  for (int j = 0; j < settle; j++) block();
  for (int i = 0; i < STEADY; i += BLOCK) {
    block();
    memcpy(out + i, left, sizeof(left));
  }
  *r = rms(out);
  double sum = 0;
  for (int h = 0; h < 5; h++) {
    partials[h] = magnitude(out, 440.0 * (h + 1));
    sum += partials[h];
  }
  if (sum <= 0) sum = 1;
  for (int h = 0; h < 5; h++) partials[h] /= sum;
}

int main(int argc, char **argv) {
  REQUIRE(argc >= 2);
  int want_editor = argc > 2 && !strcmp(argv[2], "--editor");
  const char *sz = getenv("SETTLE");
  if (sz) settle = atoi(sz);
  if (settle < 1) settle = 1;
  printf("SETTLE_BLOCKS %d (%.3f s)\n", settle, settle * (double)BLOCK / RATE);
  void *lib = lib_open(argv[1]);
  if (!lib) { fprintf(stderr, "cannot open %s\n", argv[1]); return 1; }
  const clap_plugin_entry_t *entry = (const clap_plugin_entry_t *)lib_sym(lib, "clap_entry");
  REQUIRE(entry && entry->init(argv[1]));
  const clap_plugin_factory_t *factory =
      (const clap_plugin_factory_t *)entry->get_factory(CLAP_PLUGIN_FACTORY_ID);
  REQUIRE(factory);
  p = factory->create_plugin(factory, &host, "org.tide-instruments.wavetable");
  REQUIRE(p && p->init(p));
  params = p->get_extension(p, CLAP_EXT_PARAMS);
  REQUIRE(params);

  unsigned n = params->count(p);
  printf("PARAM_COUNT %u\n", n);
  clap_param_info_t *info = calloc(n, sizeof(*info));
  double *dflt = calloc(n, sizeof(double));
  for (unsigned i = 0; i < n; i++) {
    REQUIRE(params->get_info(p, i, &info[i]));
    params->get_value(p, info[i].id, &dflt[i]);
    printf("PARAM %u %.9g %.9g %.9g 0x%x %s\n", info[i].id, info[i].min_value,
           info[i].max_value, dflt[i], info[i].flags, info[i].name);
  }

  /* FORCE=<name>=<value> redefines one default so dependent params become
   * reachable (e.g. FORCE=Filter mode=1 to exercise resonance under LP12). */
  const char *force = getenv("FORCE");
  if (force) {
    char name[64];
    double val;
    const char *eq = strrchr(force, '=');
    if (eq && eq - force < (long)sizeof(name)) {
      memcpy(name, force, eq - force);
      name[eq - force] = 0;
      val = atof(eq + 1);
      for (unsigned i = 0; i < n; i++)
        if (!strcmp(info[i].name, name)) {
          dflt[i] = val;
          printf("FORCED %s = %.9g\n", name, val);
        }
    }
  }

  REQUIRE(p->activate(p, RATE, BLOCK, BLOCK) && p->start_processing(p));

  /* Silence before any note. */
  block();
  double idle = 0;
  for (int i = 0; i < BLOCK; i++) idle += fabs(left[i]);
  printf("SILENCE_AT_START %.9g\n", idle);

  /* Frame sweep, mirroring checks/playback.c */
  clap_id shape_id = 0;
  for (unsigned i = 0; i < n; i++)
    if (!strcmp(info[i].name, "Wavetable position")) shape_id = info[i].id;
  clap_event_note_t on = note(CLAP_EVENT_NOTE_ON, 69, 64);
  queued[count++] = &on.header;
  block();
  double pre_on_64 = fabs(left[64]);
  printf("SAMPLE_AT_TIMING64 %.9g\n", pre_on_64);
  static float buf[STEADY];
  double part[5];
  double frames[7][5];
  double r;
  for (int frame = 0; frame <= 6; frame++) {
    double dmin = 0, dmax = 1;
    for (unsigned i = 0; i < n; i++)
      if (info[i].id == shape_id) { dmin = info[i].min_value; dmax = info[i].max_value; }
    clap_event_param_value_t ev = pevent(shape_id, NULL, dmin + (dmax - dmin) * frame / 6.0);
    for (unsigned i = 0; i < n; i++) if (info[i].id == shape_id) ev.cookie = info[i].cookie;
    queued[count++] = &ev.header;
    measure(buf, &r, part);
    memcpy(frames[frame], part, sizeof(part));
    printf("FRAME %d", frame);
    for (int h = 0; h < 5; h++) printf(" %.6f", part[h]);
    printf(" rms %.6f\n", r);
  }

  /* Step response: how long does a single automation step take to land?
   * Smoothing is declared as Linear(10.0), i.e. a full normalized sweep in
   * ~100 ms. Count the blocks until the morph actually arrives. */
  {
    double dmin = 0, dmax = 1;
    for (unsigned i = 0; i < n; i++)
      if (info[i].id == shape_id) { dmin = info[i].min_value; dmax = info[i].max_value; }
    static clap_event_param_value_t ev;
    count = 0;
    ev = pevent(shape_id, NULL, dmax);
    for (unsigned i = 0; i < n; i++) if (info[i].id == shape_id) ev.cookie = info[i].cookie;
    queued[count++] = &ev.header;
    measure(buf, &r, part);
    int crossed = -1;
    for (int j = 0; j < 4000; j++) {
      count = 0;
      ev = pevent(shape_id, ev.cookie, dmin);
      queued[count++] = &ev.header;
      block();
      if (crossed < 0 && fabs(left[BLOCK - 1]) < 1e-6) {}
      /* re-measure cheaply every 10 blocks */
      if (j % 10 == 9) {
        double a = 0, b = 0;
        for (int i = 0; i < 2400; i++) {
          double angle = 6.283185307179586 * 1320.0 * i / RATE;
          a += buf[i] * sin(angle);
          b += buf[i] * cos(angle);
        }
        (void)a; (void)b;
      }
      if (crossed < 0) {
        /* 1320 Hz energy relative to 440 Hz: the morph is "arrived" when the
         * third partial falls below 1% of the fundamental. */
        double a = 0, b = 0, p1 = 0, q1 = 0;
        for (int i = 0; i < BLOCK; i++) {
          int64_t t = clock_frames - BLOCK + i;
          double a3 = 6.283185307179586 * 1320.0 * t / RATE;
          double a1 = 6.283185307179586 * 440.0 * t / RATE;
          a += left[i] * sin(a3);
          b += left[i] * cos(a3);
          p1 += left[i] * sin(a1);
          q1 += left[i] * cos(a1);
        }
        double f3 = hypot(a, b) * 2 / BLOCK;
        double f1 = hypot(p1, q1) * 2 / BLOCK;
        if (j % 250 == 249)
          printf("  STEP t=%6.2fs f1=%.6f f3/f1=%.6f\n",
                 (j + 1) * (double)BLOCK / RATE, f1, f1 > 1e-9 ? f3 / f1 : -1);
        if (crossed < 0 && f1 > 1e-9 && f3 / f1 < 0.01) crossed = j + 1;
      }
    }
    printf("STEP shape max -> min : settled_after_blocks %d (%.3f s)\n",
           crossed, crossed > 0 ? crossed * (double)BLOCK / RATE : -1.0);
  }

  /* Filter-mode sweep: each mode must sound measurably different. */
  {
    clap_id mode_id = 0;
    void *mode_cookie = NULL;
    double mode_max = 4;
    for (unsigned i = 0; i < n; i++)
      if (!strcmp(info[i].name, "Filter mode")) {
        mode_id = info[i].id;
        mode_cookie = info[i].cookie;
        mode_max = info[i].max_value;
      }
    for (int m = 0; mode_id && m <= (int)mode_max; m++) {
      static clap_event_param_value_t e1[2];
      static clap_event_note_t nn, nf;
      count = 0;
      e1[0] = pevent(shape_id, NULL, 0.5);
      e1[1] = pevent(mode_id, mode_cookie, m);
      queued[count++] = &e1[0].header;
      queued[count++] = &e1[1].header;
      block();
      count = 0;
      nn = note(CLAP_EVENT_NOTE_ON, 69, 0);
      queued[count++] = &nn.header;
      measure(buf, &r, part);
      printf("MODE %d", m);
      for (int h = 0; h < 5; h++) printf(" %.6f", part[h]);
      printf(" rms %.6f\n", r);
      count = 0;
      nf = note(CLAP_EVENT_NOTE_OFF, 69, 0);
      queued[count++] = &nf.header;
      for (int j = 0; j < 80; j++) block();
    }
  }

  /* Per-parameter effect audit. Events must outlive the block() calls that
   * deliver them, so they live in static storage, not on the stack. */
  static clap_event_param_value_t evs[128];
  for (unsigned i = 0; i < n; i++) {
    double lo = info[i].min_value, hi = info[i].max_value;
    double probe[3] = {lo, hi, dflt[i]};
    double got[3];
    double part5[5];
    for (int s = 0; s < 3; s++) {
      /* Re-trigger so attack/decay/sustain take effect on this probe. */
      static clap_event_note_t non;
      count = 0;
      for (unsigned k = 0; k < n; k++) {
        double v = (k == i) ? probe[s] : dflt[k];
        evs[k] = pevent(info[k].id, info[k].cookie, v);
        queued[count++] = &evs[k].header;
      }
      block();
      count = 0;
      non = note(CLAP_EVENT_NOTE_ON, 69, 0);
      queued[count++] = &non.header;
      measure(buf, &got[s], part5);
      count = 0;
      static clap_event_note_t noff;
      noff = note(CLAP_EVENT_NOTE_OFF, 69, 0);
      queued[count++] = &noff.header;
      for (int j = 0; j < 40; j++) block();
    }
    double spread = 0;
    for (int a = 0; a < 3; a++)
      for (int b = a + 1; b < 3; b++) {
        double d = fabs(got[a] - got[b]);
        if (d > spread) spread = d;
      }
    printf("EFFECT %-22s probe[min=%.6f max=%.6f def=%.6f] rms=%.6f/%.6f/%.6f "
           "spread=%.6f %s\n",
           info[i].name, probe[0], probe[1], probe[2], got[0], got[1], got[2],
           spread, spread > 1e-4 ? "ACTIVE" : "INERT");
  }

  if (want_editor) {
    const clap_plugin_gui_t *gui = p->get_extension(p, CLAP_EXT_GUI);
    REQUIRE(gui);
#ifdef _WIN32
    const char *api = CLAP_WINDOW_API_WIN32;
#else
    const char *api = CLAP_WINDOW_API_X11;
#endif
    printf("GUI_API_SUPPORTED %s %d\n", api, gui->is_api_supported(p, api, false));
    if (gui->is_api_supported(p, api, false)) {
      REQUIRE(gui->create(p, api, false));
      uint32_t w = 0, h = 0;
      REQUIRE(gui->get_size(p, &w, &h));
      printf("GUI_SIZE %u %u\n", w, h);
#ifdef _WIN32
      HWND parent = CreateWindowA("STATIC", "probe", WS_OVERLAPPEDWINDOW, -3200, -3200,
                                  800, 600, NULL, NULL, GetModuleHandle(NULL), NULL);
      clap_window_t win = {.api = api, .win32 = parent};
      REQUIRE(parent);
#else
      unsigned long xwin = 0;
      const char *env = getenv("XPROBE_WINDOW");
      if (env) xwin = strtoul(env, NULL, 0);
      clap_window_t win = {.api = api, .x11 = xwin};
#endif
      printf("GUI_SET_PARENT %d\n", gui->set_parent(p, &win));
      printf("GUI_SHOW %d\n", gui->show(p));
      gui->hide(p);
      gui->destroy(p);
#ifdef _WIN32
      DestroyWindow(parent);
#endif
    }
  }

  p->stop_processing(p);
  p->deactivate(p);
  p->destroy(p);
  entry->deinit();
  lib_close(lib);
  free(info);
  free(dflt);
  puts("PROBE_DONE");
  return 0;
}
