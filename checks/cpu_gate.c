/* CPU profiling gate for the Tide DSP (Serum-2 parity P3).
 *
 * Drives the REAL wrapper at a worst-case load (full 8-voice polyphony, all four
 * oscillators at 16-voice unison) and asserts the engine renders faster than
 * realtime at 44.1 kHz / 256-frame buffers (dropout-free headroom). Reports the
 * average and peak per-callback cost. This is a sustainability gate (total render
 * wall-time < audio duration), robust to scheduler jitter on a loaded machine.
 *
 *   gcc -O2 -I checks/sdk checks/cpu_gate.c -ldl -lm -o cpu_gate
 *   ./cpu_gate <libtide.so|tide.dll>
 */
#include <clap/entry.h>
#include <clap/ext/params.h>
#include <clap/factory/plugin-factory.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef _WIN32
#include <windows.h>
static void *lib_open(const char *p) { return (void *)LoadLibraryA(p); }
static void *lib_sym(void *h, const char *s) { return (void *)GetProcAddress((HMODULE)h, s); }
#else
#include <dlfcn.h>
static void *lib_open(const char *p) { return dlopen(p, RTLD_NOW | RTLD_LOCAL); }
static void *lib_sym(void *h, const char *s) { return dlsym(h, s); }
#endif

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "cpu_gate setup failed line %d: %s\n", __LINE__, #x); exit(2); } } while (0)

enum { RATE = 44100, B = 256, MAXB = 512 };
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
static const clap_host_t host = {CLAP_VERSION_INIT, NULL, "Tide cpu gate", "Tide", "", "1", qext, noop, noop, noop};

static int block(int n) {
  float *channels[] = {left, right};
  clap_audio_buffer_t audio = {.data32 = channels, .channel_count = 2};
  clap_input_events_t in = {NULL, qsize, qget};
  clap_output_events_t out = {NULL, qpush};
  clap_process_t process = {.steady_time = clock_frames, .frames_count = n,
                            .audio_outputs = &audio, .audio_outputs_count = 1,
                            .in_events = &in, .out_events = &out};
  int r = p->process(p, &process);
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
static int set_by_name(const char *name, double norm) {
  clap_param_info_t info;
  for (uint32_t i = 0; i < params->count(p); i++) {
    params->get_info(p, i, &info);
    if (strcmp(info.name, name) == 0) {
      clap_event_param_value_t *e = malloc(sizeof *e);
      *e = (clap_event_param_value_t){.header = {sizeof(*e), 0, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, 0},
                                      .param_id = info.id, .cookie = info.cookie, .note_id = -1, .port_index = -1,
                                      .channel = -1, .key = -1, .value = norm};
      queued[count++] = &e->header;
      return 1;
    }
  }
  return 0;
}
static double now_sec(void) {
  struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec + ts.tv_nsec * 1e-9;
}

/* Render total_frames in B-frame blocks; return wall time, set avg/peak/nonfinite. */
static double run_load(int total_frames, double *avg, double *peak, int *nonfinite) {
  double t0 = now_sec();
  double pk = 0, sum = 0; int nb = 0, nf = 0, done = 0;
  while (done < total_frames) {
    int n = total_frames - done; if (n > B) n = B;
    double c0 = now_sec();
    REQUIRE(block(n));
    double dt = now_sec() - c0;
    sum += dt; nb++; if (dt > pk) pk = dt;
    for (int i = 0; i < n; i++) if (!isfinite(left[i]) || !isfinite(right[i])) nf = 1;
    done += n;
  }
  *avg = sum / nb; *peak = pk; *nonfinite = nf;
  return now_sec() - t0;
}

int main(int argc, char **argv) {
  REQUIRE(argc >= 2);
  setvbuf(stdout, NULL, _IOLBF, 0);
  void *lib = lib_open(argv[1]); REQUIRE(lib);
  const clap_plugin_entry_t *entry = lib_sym(lib, "clap_entry"); REQUIRE(entry);
  REQUIRE(entry->init(argv[1]));
  const clap_plugin_factory_t *fac = entry->get_factory(CLAP_PLUGIN_FACTORY_ID); REQUIRE(fac);
  REQUIRE(fac->get_plugin_count(fac) >= 1);
  const clap_plugin_descriptor_t *desc = fac->get_plugin_descriptor(fac, 0); REQUIRE(desc);
  p = fac->create_plugin(fac, &host, desc->id); REQUIRE(p);
  REQUIRE(p->init(p));
  params = p->get_extension(p, CLAP_EXT_PARAMS); REQUIRE(params);
  REQUIRE(p->activate(p, RATE, 1, MAXB));

  /* Case 1: full polyphony — 8 notes, all four oscs at 16-voice unison (the
   * global subvoice budget thins unison under polyphony; exercises the budget). */
  REQUIRE(set_by_name("Osc A on", 1.0)); REQUIRE(set_by_name("Osc B on", 1.0));
  REQUIRE(set_by_name("Osc C on", 1.0)); REQUIRE(set_by_name("Osc D on", 1.0));
  REQUIRE(set_by_name("Osc A unison", 1.0)); REQUIRE(set_by_name("Osc B unison", 1.0));
  REQUIRE(set_by_name("Osc C uni", 1.0)); REQUIRE(set_by_name("Osc D uni", 1.0));
  const int keys[8] = {60, 62, 64, 65, 67, 69, 71, 72};
  for (int i = 0; i < 8; i++) note(CLAP_EVENT_NOTE_ON, keys[i], 0);
  double avg1, peak1; int nf1;
  double wall1 = run_load(RATE * 2, &avg1, &peak1, &nf1);
  double budget = (double)B / RATE;
  double audio1 = (double)(RATE * 2) / RATE;
  printf("INFO  case1(poly) avg=%.3fms peak=%.3fms budget=%.3fms load=%.1f%%\n",
         avg1 * 1e3, peak1 * 1e3, budget * 1e3, 100.0 * wall1 / audio1);

  /* Case 2: single note, oscs A+B at 16-voice unison (32 subvoices, budget 32 →
   * NO thinning) — exercises the full 16-unison render path added in P3. */
  p->deactivate(p); p->destroy(p);
  p = fac->create_plugin(fac, &host, desc->id); REQUIRE(p); REQUIRE(p->init(p));
  params = p->get_extension(p, CLAP_EXT_PARAMS); REQUIRE(params);
  REQUIRE(p->activate(p, RATE, 1, MAXB));
  clock_frames = 0; count = 0;
  REQUIRE(set_by_name("Osc A on", 1.0)); REQUIRE(set_by_name("Osc B on", 1.0));
  REQUIRE(set_by_name("Osc A unison", 1.0)); REQUIRE(set_by_name("Osc B unison", 1.0));
  REQUIRE(set_by_name("Osc A detune", 0.5)); REQUIRE(set_by_name("Osc B detune", 0.5));
  note(CLAP_EVENT_NOTE_ON, 69, 0);
  double avg2, peak2; int nf2;
  double wall2 = run_load(RATE * 2, &avg2, &peak2, &nf2);
  double audio2 = (double)(RATE * 2) / RATE;
  printf("INFO  case2(16uni) avg=%.3fms peak=%.3fms budget=%.3fms load=%.1f%%\n",
         avg2 * 1e3, peak2 * 1e3, budget * 1e3, 100.0 * wall2 / audio2);

  int fail = 0;
  if (nf1 || nf2) { printf("FAIL  non-finite output under load\n"); fail = 1; }
  else printf("PASS  finite output under worst-case load\n");
  if (wall1 < audio1 && wall2 < audio2) printf("PASS  realtime-sustainable (both cases)\n");
  else { printf("FAIL  not realtime\n"); fail = 1; }
  if (avg1 < budget && avg2 < budget) printf("PASS  avg callback within budget (both cases)\n");
  else { printf("FAIL  avg callback over budget\n"); fail = 1; }
  /* Peak guard with jitter tolerance (scheduler spikes, not true dropouts). */
  if (peak1 < budget * 3 && peak2 < budget * 3) printf("PASS  peak callback within 3x budget\n");
  else { printf("FAIL  peak callback exceeds 3x budget (dropout risk)\n"); fail = 1; }

  printf("SUMMARY %s\n", fail ? "FAIL" : "PASS");
  p->destroy(p);
  return fail ? 1 : 0;
}
