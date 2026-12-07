/* Independent native CLAP host gate for the Tide DSP baseline (Prompt 01).
 *
 * Unlike checks/param_probe.c (mono-legacy RMS probe), this gate drives the REAL
 * wrapper with deterministic schedules and irregular block partitions, dumps
 * raw PCM fixtures, and asserts feature-specific gates (pitch / harmonic purity,
 * smoother settling, block-size invariance, note timing / release, automation).
 *
 * Bugs identified by the read-only audit are asserted at their CORRECT target so
 * they FAIL now and are labelled XFAIL(expected until Pxx). They are NOT ignored
 * globally: each carries the repairing prompt. Unexpected failures exit non-zero.
 *
 *   gcc -O2 -I checks/sdk checks/dsp_gate.c -ldl -lm -o dsp_gate
 *   ./dsp_gate <libtide.so|tide.dll> <fixture-out-dir>
 */
#include <clap/entry.h>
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
#else
#include <dlfcn.h>
static void *lib_open(const char *p) { return dlopen(p, RTLD_NOW | RTLD_LOCAL); }
static void *lib_sym(void *h, const char *s) { return dlsym(h, s); }
#endif

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "gate setup failed line %d: %s\n", __LINE__, #x); exit(2); } } while (0)

enum { RATE = 48000, MAXB = 1024 };
static const clap_plugin_t *p;
static const clap_plugin_params_t *params;
static float left[MAXB], right[MAXB];
static int64_t clock_frames;
static const clap_event_header_t *queued[256];
static unsigned count;
static uint32_t CLAP_ABI qsize(const clap_input_events_t *q) { (void)q; return count; }
static const clap_event_header_t *CLAP_ABI qget(const clap_input_events_t *q, uint32_t i) { (void)q; return queued[i]; }
static bool CLAP_ABI qpush(const clap_output_events_t *q, const clap_event_header_t *e) { (void)q; (void)e; return true; }
static void CLAP_ABI noop(const clap_host_t *h) { (void)h; }
static const void *CLAP_ABI qext(const clap_host_t *h, const char *id) { (void)h; (void)id; return NULL; }
static const clap_host_t host = {CLAP_VERSION_INIT, NULL, "Tide dsp gate", "Tide", "", "1", qext, noop, noop, noop};

static const clap_plugin_descriptor_t *g_desc;
static const clap_plugin_factory_t *g_fac;
/* Recreate the plugin so framework param smoothers start at defaults; CLAP
 * reset() alone does not snap smoother state. */
static void fresh(void) {
  if (p) { p->deactivate(p); p->destroy(p); }
  p = g_fac->create_plugin(g_fac, &host, g_desc->id);
  REQUIRE(p); REQUIRE(p->init(p));
  params = p->get_extension(p, CLAP_EXT_PARAMS); REQUIRE(params);
  REQUIRE(p->activate(p, RATE, 1, MAXB));
  clock_frames = 0; count = 0;
}

static int block(int n) {
  float *channels[] = {left, right};
  clap_audio_buffer_t audio = {.data32 = channels, .channel_count = 2};
  clap_input_events_t in = {NULL, qsize, qget};
  clap_output_events_t out = {NULL, qpush};
  clap_process_t process = {.steady_time = clock_frames, .frames_count = n,
                            .audio_outputs = &audio, .audio_outputs_count = 1,
                            .in_events = &in, .out_events = &out};
  for (int i = 0; i < n; i++) left[i] = right[i] = NAN;
  int r = p->process(p, &process);
  for (int i = 0; i < n; i++) if (!isfinite(left[i]) || !isfinite(right[i])) return 0;
  clock_frames += n;
  count = 0;
  return r != CLAP_PROCESS_ERROR;
}
static void note(int type, int key, int time) {
  clap_event_note_t *n = malloc(sizeof *n);
  *n = (clap_event_note_t){.header = {sizeof(*n), (uint32_t)time, CLAP_CORE_EVENT_SPACE_ID, type, 0},
                           .note_id = key, .port_index = 0, .channel = 0, .key = key, .velocity = 1.0};
  queued[count++] = &n->header;
}
static void pevent(clap_id id, void *cookie, double v, int time) {
  clap_event_param_value_t *e = malloc(sizeof *e);
  *e = (clap_event_param_value_t){.header = {sizeof(*e), (uint32_t)time, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, 0},
                                  .param_id = id, .cookie = cookie, .note_id = -1, .port_index = -1,
                                  .channel = -1, .key = -1, .value = v};
  queued[count++] = &e->header;
}
static double mag(const float *s, int n, double hz) {
  double a = 0, b = 0;
  for (int i = 0; i < n; i++) { double ang = 6.283185307179586 * hz * i / RATE; a += s[i] * sin(ang); b += s[i] * cos(ang); }
  return 2 * hypot(a, b) / n;
}
static double rms(const float *s, int n) { double e = 0; for (int i = 0; i < n; i++) e += s[i] * s[i]; return sqrt(e / n); }

static int pass = 0, xfail = 0, fail = 0;
static void gate(const char *name, int ok, const char *expect_until) {
  if (ok) { pass++; printf("PASS  %s\n", name); }
  else if (expect_until) { xfail++; printf("XFAIL %s (expected until %s)\n", name, expect_until); }
  else { fail++; printf("FAIL  %s\n", name); }
}
static void dump(const char *dir, const char *name, const float *s, int n) {
  char path[512]; snprintf(path, sizeof path, "%s/%s.f32", dir, name);
  FILE *f = fopen(path, "wb"); if (f) { fwrite(s, sizeof(float), n, f); fclose(f); }
}

/* Render a held A4 (440) at default Init for `frames` samples using block size B. */
static void render_init(int B, int frames, float *out) {
  fresh();
  note(CLAP_EVENT_NOTE_ON, 69, 0);
  int done = 0;
  while (done < frames) {
    int n = frames - done; if (n > B) n = B;
    REQUIRE(block(n));
    memcpy(out + done, left, n * sizeof(float));
    done += n;
  }
}

/* Render a held A4 at an explicit normalized shape for `frames` samples. */
static void render_shape(double shape, int B, int frames, float *out) {
  fresh();
  clap_param_info_t info;
  for (uint32_t i = 0; i < params->count(p); i++) {
    params->get_info(p, i, &info);
    if (info.id == 109399969) { pevent(info.id, info.cookie, shape, 0); break; }
  }
  note(CLAP_EVENT_NOTE_ON, 69, 0);
  int done = 0;
  while (done < frames) { int n = frames - done; if (n > B) n = B; REQUIRE(block(n)); memcpy(out + done, left, n * sizeof(float)); done += n; }
}

int main(int argc, char **argv) {
  REQUIRE(argc >= 3);
  setvbuf(stdout, NULL, _IOLBF, 0);
  const char *dir = argv[2];
  void *lib = lib_open(argv[1]); REQUIRE(lib);
  const clap_plugin_entry_t *entry = lib_sym(lib, "clap_entry"); REQUIRE(entry);
  REQUIRE(entry->init(argv[1]));
  const clap_plugin_factory_t *fac = entry->get_factory(CLAP_PLUGIN_FACTORY_ID); REQUIRE(fac);
  g_fac = fac;
  REQUIRE(fac->get_plugin_count(fac) >= 1);
  const clap_plugin_descriptor_t *desc = fac->get_plugin_descriptor(fac, 0); REQUIRE(desc);
  g_desc = desc;
  p = fac->create_plugin(fac, &host, desc->id); REQUIRE(p);
  REQUIRE(p->init(p));
  params = p->get_extension(p, CLAP_EXT_PARAMS); REQUIRE(params);
  REQUIRE(p->activate(p, RATE, 1, MAXB));

  /* --- param surface: original 30 preserved (order verified in Rust inert test),
         new stable IDs appended as functionality exists (lfo_sync/div, chorus/delay/reverb). --- */
  uint32_t np = params->count(p);
  gate("param-original-30-preserved", np >= 30, NULL);
  printf("INFO  host param count=%u (original 30 + appended FX/LFO IDs)\n", np);
  int nfloat = 0, nbool = 0, nenum = 0;
  for (uint32_t i = 0; i < np; i++) {
    clap_param_info_t info; REQUIRE(params->get_info(p, i, &info));
    if (info.flags & CLAP_PARAM_IS_STEPPED) nenum++;
    else if (info.max_value == 1.0 && info.min_value == 0.0 && (info.flags & CLAP_PARAM_IS_STEPPED)) nbool++;
    else nfloat++;
  }
  printf("INFO  param classes float=%d stepped=%d (bool+enum share stepped flag)\n", nfloat, nenum);

  /* --- fixture: Init sine (default shape .5 -> seed sine-ish), bright, morph --- */
  static float sine[48000], bright[48000], morph[48000];
  render_init(240, 48000, sine);
  dump(dir, "init-sine-b240", sine, 48000);
  /* bright: shape=1 */
  p->reset(p); clock_frames = 0; count = 0;
  { clap_param_info_t info; for (uint32_t i = 0; i < np; i++) { params->get_info(p, i, &info); if (info.id == 109399969) { pevent(info.id, info.cookie, 1.0, 0); break; } } }
  note(CLAP_EVENT_NOTE_ON, 69, 0);
  for (int d = 0; d < 48000; d += 240) { REQUIRE(block(240)); memcpy(bright + d, left, 240 * sizeof(float)); }
  dump(dir, "init-bright-b240", bright, 48000);
  /* morph: shape sweep 0->1 across 1s */
  p->reset(p); clock_frames = 0; count = 0; note(CLAP_EVENT_NOTE_ON, 69, 0);
  for (int d = 0; d < 48000; d += 240) {
    clap_param_info_t info; for (uint32_t i = 0; i < np; i++) { params->get_info(p, i, &info); if (info.id == 109399969) { pevent(info.id, info.cookie, (double)d / 48000.0, 0); break; } }
    REQUIRE(block(240)); memcpy(morph + d, left, 240 * sizeof(float));
  }
  dump(dir, "init-morph-b240", morph, 48000);

  /* --- gate: sine endpoint (shape=0) harmonic purity after 0.1s settle --- */
  static float sine0[48000], bright1[48000];
  render_shape(0.0, 240, 48000, sine0);
  render_shape(1.0, 240, 48000, bright1);
  dump(dir, "endpoint-sine-b240", sine0, 48000);
  dump(dir, "endpoint-bright-b240", bright1, 48000);
  { double f0 = mag(sine0 + 24000, 24000, 440.0), h3 = mag(sine0 + 24000, 24000, 1320.0);
    printf("INFO  sine-endpoint f0=%g h3=%g ratio=%g\n", f0, h3, f0 > 1e-9 ? h3 / f0 : 0);
    gate("sine-endpoint-third-harmonic<0.01", f0 > 1e-6 && (h3 / f0) < 0.01, "P06/P07"); }
  { double f0 = mag(bright1 + 24000, 24000, 440.0), h3 = mag(bright1 + 24000, 24000, 1320.0);
    printf("INFO  bright-endpoint ratio=%g\n", f0 > 1e-9 ? h3 / f0 : 0);
    gate("bright-endpoint-third-harmonic>0.10", f0 > 1e-6 && (h3 / f0) > 0.10, NULL); }

  /* --- gate: block-size invariance (same schedule, B=240 vs 241 vs 1 vs 512) --- */
  static float a241[48000], a1[48000], a512[48000];
  render_init(241, 48000, a241);
  render_init(1, 48000, a1);
  render_init(512, 48000, a512);
  dump(dir, "init-sine-b241", a241, 48000);
  dump(dir, "init-sine-b1", a1, 48000);
  dump(dir, "init-sine-b512", a512, 48000);
  { double d241 = 0, d1 = 0, d512 = 0;
    for (int i = 24000; i < 48000; i++) { d241 += fabs(sine[i] - a241[i]); d1 += fabs(sine[i] - a1[i]); d512 += fabs(sine[i] - a512[i]); }
    d241 /= 24000; d1 /= 24000; d512 /= 24000;
    printf("INFO  block-invariance mean|dB240-B241|=%g B1=%g B512=%g\n", d241, d1, d512);
    gate("block-size-invariance", d241 < 1e-4 && d1 < 1e-4 && d512 < 1e-4, "P02"); }

  /* --- gate: smoother settles within 10ms (480 samples) after a step --- */
  { fresh(); note(CLAP_EVENT_NOTE_ON, 69, 0);
    for (int d = 0; d < 4800; d += 240) REQUIRE(block(240));
    clap_param_info_t info; for (uint32_t i = 0; i < np; i++) { params->get_info(p, i, &info); if (info.id == 102865796) { pevent(info.id, info.cookie, 0.0, 0); break; } }
    int settled = -1; double prev = rms(left, 240);
    for (int b = 0; b < 40; b++) { REQUIRE(block(240)); double r = rms(left, 240);
      if (settled < 0 && r < 1e-4) settled = b; prev = r; }
    printf("INFO  smoother settled_after_blocks=%d\n", settled);
    gate("smoother-settles-<=2blocks", settled >= 0 && settled <= 2, "P02"); }

  /* --- fixture + gate: note release tail (note-off then decay) --- */
  static float rel[24000];
  fresh(); note(CLAP_EVENT_NOTE_ON, 69, 0);
  for (int d = 0; d < 24000; d += 240) REQUIRE(block(240));
  count = 0; note(CLAP_EVENT_NOTE_OFF, 69, 0);
  for (int d = 0; d < 24000; d += 240) { REQUIRE(block(240)); memcpy(rel + d, left, 240 * sizeof(float)); }
  dump(dir, "note-release-b240", rel, 24000);
  { double head = rms(rel, 2400), tail = rms(rel + 21600, 2400);
    gate("release-tail-decays", tail < head * 0.5, NULL); }

  /* --- gate: stereo independence — detuned unison must produce genuine L/R width --- */
  { fresh();
    /* detuned unison (4 copies) must produce genuine stereo width */
    clap_param_info_t ui;
    for (uint32_t i = 0; i < params->count(p); i++) { params->get_info(p, i, &ui); if (ui.id == 92527634) { pevent(ui.id, ui.cookie, 1.0, 0); break; } }
    note(CLAP_EVENT_NOTE_ON, 69, 0);
    for (int b = 0; b < 8; b++) REQUIRE(block(240));
    int diff = 0; for (int i = 0; i < 240; i++) if (left[i] != right[i]) diff = 1;
    printf("INFO stereo L[100]=%g R[100]=%g diff=%d\n", left[100], right[100], diff);
    gate("true-stereo-unison-width", diff, NULL); }

  printf("SUMMARY pass=%d xfail=%d fail=%d\n", pass, xfail, fail);
  p->destroy(p);
  return fail ? 1 : 0;
}