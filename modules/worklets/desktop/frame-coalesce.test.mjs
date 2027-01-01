import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, test } from 'vitest';

const repoRoot = path.resolve(import.meta.dirname, '../../..');
const workletsCppDir = path.join(repoRoot, 'modules/worklets/desktop/cpp');
const gestureCppDir = path.join(
  repoRoot,
  'modules/gesture-handler/desktop/cpp',
);

const CPP_TEST_SOURCE = String.raw`
#include "GPUIFrameScheduler.h"
#include "GPUIGestureEngine.h"

#include <cassert>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

namespace {

using gpui_gesture_handler::GestureConfig;
using gpui_gesture_handler::GestureEngine;
using gpui_gesture_handler::PointerEvent;
using gpui_gesture_handler::RecognizedEvents;
using gpui_worklets::FrameScheduler;

constexpr int32_t kPhaseBegin = 0;
constexpr int32_t kPhaseMove = 1;
constexpr int32_t kPhaseEnd = 2;
constexpr int32_t kPhaseCancel = 3;
constexpr int32_t kPhaseTick = 4;

constexpr int32_t kBegan = 2;
constexpr int32_t kCancelled = 3;
constexpr int32_t kActive = 4;
constexpr int32_t kEnd = 5;

struct HostHarness {
  std::unordered_map<std::string, bool> frameDemandByOwner;
  std::vector<bool> aggregateFrameDemandTransitions;
  std::unordered_map<std::string, uint64_t> pendingWorkByOwner;
  bool testDriverEnabled{true};
  bool hasQueuedUIJobs{false};
  int workletUpdates{0};
  int stateChanges{0};
  int performOperationsCalls{0};
  float latestWorkletTranslationX{0};
  float latestWorkletTranslationY{0};
  float latestCommittedTranslationX{0};
  float latestCommittedTranslationY{0};
  std::vector<std::string> timeline;
  bool reentrantFlushOnce{false};

  FrameScheduler scheduler;
  GestureEngine gestures;

  HostHarness()
      : scheduler(FrameScheduler::Hooks{
            .setFramesRequested =
                [this](bool needed) {
                  setFrameDemand("worklets", needed);
                },
            .reportPendingWork =
                [this](uint64_t count) {
                  setPendingWork("worklets", count);
                },
            .hasPendingUIJobs = [this]() { return hasQueuedUIJobs; },
            .isPendingWorkReportingEnabled =
                [this]() { return testDriverEnabled; },
        }),
        gestures(GestureEngine::Hooks{
            .setFramesRequested =
                [this](bool needed) {
                  setFrameDemand("gesture-handler", needed);
                },
            .reportPendingWork =
                [this](uint64_t count) {
                  setPendingWork("gesture-handler", count);
                },
            .isPendingWorkReportingEnabled =
                [this]() { return testDriverEnabled; },
        }) {
    scheduler.setAfterFrame([this]() {
      ++performOperationsCalls;
      latestCommittedTranslationX = latestWorkletTranslationX;
      latestCommittedTranslationY = latestWorkletTranslationY;
      timeline.push_back("performOperations");
      if (reentrantFlushOnce) {
        reentrantFlushOnce = false;
        scheduler.requestFlush();
      }
    });
  }

  bool anyFrameRequested() const {
    for (const auto& [_, requested] : frameDemandByOwner) {
      if (requested) return true;
    }
    return false;
  }

  uint64_t totalPendingWork() const {
    uint64_t total = 0;
    for (const auto& [_, count] : pendingWorkByOwner) {
      total += count;
    }
    return total;
  }

  void setFrameDemand(const std::string& owner, bool needed) {
    const bool before = anyFrameRequested();
    frameDemandByOwner[owner] = needed;
    const bool after = anyFrameRequested();
    if (before != after) {
      aggregateFrameDemandTransitions.push_back(after);
    }
  }

  void setPendingWork(const std::string& owner, uint64_t count) {
    if (count == 0) {
      pendingWorkByOwner.erase(owner);
    } else {
      pendingWorkByOwner[owner] = count;
    }
  }

  void dispatchRecognized(const RecognizedEvents& events) {
    for (const auto& event : events.viewEvents) {
      if (event.eventType == "topGestureHandlerStateChange") {
        ++stateChanges;
        timeline.push_back(
            "state:" + std::to_string(event.payload.state));
        scheduler.requestFlush();
      } else if (event.eventType == "topGestureHandlerEvent") {
        ++workletUpdates;
        latestWorkletTranslationX = event.payload.translationX;
        latestWorkletTranslationY = event.payload.translationY;
        timeline.push_back(
            "update:" +
            std::to_string(static_cast<int>(event.payload.translationX)) + "," +
            std::to_string(static_cast<int>(event.payload.translationY)));
        scheduler.requestFlush();
      }
    }
  }

  RecognizedEvents sendPointer(const PointerEvent& pointer) {
    auto events = gestures.processPointer(pointer);
    dispatchRecognized(events);
    return events;
  }

  // Exact GpuiHost::on_frame order:
  // 1. dispatchPointerTick (phase == 4) -> Reanimated handleRawEvent -> requestFlush
  // 2. gpui_worklets::onFrame -> callbacks -> afterFrame (performOperations)
  // 3. gesture-handler frame callback (clears gesture-handler frame demand when idle)
  void runHostFrame(
      double timestampMs,
      bool gestureCallbackFirst = false,
      const std::function<void()>& preFrame = nullptr) {
    PointerEvent tick;
    tick.phase = kPhaseTick;
    tick.timestamp = timestampMs;
    auto tickEvents = gestures.processPointer(tick);
    dispatchRecognized(tickEvents);

    if (gestureCallbackFirst) {
      gestures.onFrame();
    }
    scheduler.runFrame(
        preFrame,
        [timestampMs](std::function<void(double)>& cb) { cb(timestampMs); },
        [](std::function<void()>& after) { after(); });
    if (!gestureCallbackFirst) {
      gestures.onFrame();
    }
  }
};

void testRapidPanMovesCoalesceToSingleFrameWithLatestCoords() {
  for (bool gestureCallbackFirst : {false, true}) {
    HostHarness host;
    host.gestures.createHandler(1, "Pan", GestureConfig{});
    host.gestures.attachHandler(1, 100, 1); // worklet actionType

    host.sendPointer({{100}, 10.0f, 20.0f, kPhaseBegin, 100.0});
    assert(host.performOperationsCalls == 0);
    assert(host.workletUpdates == 0);

    // First move crosses minDist (3.0) -> activates Pan; subsequent moves
    // overwrite pendingMove without running worklets or performOperations.
    host.sendPointer({{100}, 20.0f, 20.0f, kPhaseMove, 102.0});
    host.sendPointer({{100}, 40.0f, 25.0f, kPhaseMove, 104.0});
    host.sendPointer({{100}, 70.0f, 30.0f, kPhaseMove, 106.0});
    host.sendPointer({{100}, 110.0f, 35.0f, kPhaseMove, 108.0});
    host.sendPointer({{100}, 160.0f, 42.0f, kPhaseMove, 110.0});

    assert(host.workletUpdates == 0);
    assert(host.performOperationsCalls == 0);
    assert(host.anyFrameRequested());
    assert(host.totalPendingWork() >= 1);

    // No frame-demand ping-pong before the frame runs.
    assert(host.aggregateFrameDemandTransitions.size() == 1);
    assert(host.aggregateFrameDemandTransitions[0] == true);

    host.timeline.clear();
    host.runHostFrame(116.0, gestureCallbackFirst);

    assert(host.workletUpdates == 1);
    assert(host.performOperationsCalls == 1);
    assert(std::fabs(host.latestCommittedTranslationX - 150.0f) < 0.001f);
    assert(std::fabs(host.latestCommittedTranslationY - 22.0f) < 0.001f);
    // Ordering: latest move updates worklet strictly BEFORE performOperations.
    assert(host.timeline.size() == 2);
    assert(host.timeline[0] == "update:150,22");
    assert(host.timeline[1] == "performOperations");

    // Idle stop: once drained, both owners release frame demand and pending work.
    assert(!host.anyFrameRequested());
    assert(host.totalPendingWork() == 0);
    // Exactly one rising edge (true) and one falling edge (false) — no ping-pong.
    assert(host.aggregateFrameDemandTransitions.size() == 2);
    assert(host.aggregateFrameDemandTransitions[1] == false);

    // Subsequent idle frame does not invoke performOperations again.
    host.runHostFrame(132.0, gestureCallbackFirst);
    assert(host.performOperationsCalls == 1);
  }
}

void testImmediateTerminalFlushOnEnd() {
  HostHarness host;
  host.gestures.createHandler(1, "Pan", GestureConfig{});
  host.gestures.attachHandler(1, 100, 1);

  host.sendPointer({{100}, 10.0f, 10.0f, kPhaseBegin, 100.0});
  host.sendPointer({{100}, 30.0f, 10.0f, kPhaseMove, 102.0});
  host.sendPointer({{100}, 95.0f, 25.0f, kPhaseMove, 104.0});
  assert(host.workletUpdates == 0);
  assert(host.performOperationsCalls == 0);

  host.timeline.clear();
  host.sendPointer({{100}, 95.0f, 25.0f, kPhaseEnd, 106.0});

  // Quick flick release flushes latest coalesced update strictly before kEnd.
  assert(host.workletUpdates == 1);
  assert(host.timeline.size() == 2);
  assert(host.timeline[0] == "update:85,15");
  assert(host.timeline[1] == ("state:" + std::to_string(kEnd)));
  assert(host.performOperationsCalls == 0);
  assert(host.anyFrameRequested());
  assert(host.totalPendingWork() >= 1);

  host.runHostFrame(116.0);
  assert(host.performOperationsCalls == 1);
  assert(std::fabs(host.latestCommittedTranslationX - 85.0f) < 0.001f);
  assert(std::fabs(host.latestCommittedTranslationY - 15.0f) < 0.001f);
  assert(!host.anyFrameRequested());
  assert(host.totalPendingWork() == 0);
}

void testImmediateTerminalFlushOnCancel() {
  HostHarness host;
  host.gestures.createHandler(1, "Pan", GestureConfig{});
  host.gestures.attachHandler(1, 100, 1);

  host.sendPointer({{100}, 10.0f, 10.0f, kPhaseBegin, 100.0});
  host.sendPointer({{100}, 30.0f, 10.0f, kPhaseMove, 102.0});
  host.sendPointer({{100}, 60.0f, 15.0f, kPhaseMove, 104.0});
  host.timeline.clear();
  host.sendPointer({{100}, 60.0f, 15.0f, kPhaseCancel, 106.0});

  assert(host.workletUpdates == 1);
  assert(host.timeline.size() == 2);
  assert(host.timeline[0] == "update:50,5");
  assert(host.timeline[1] == ("state:" + std::to_string(kCancelled)));

  host.runHostFrame(116.0);
  assert(host.performOperationsCalls == 1);
  assert(!host.anyFrameRequested());
  assert(host.totalPendingWork() == 0);
}

void testJsThreadPanCoalescingAndTapAndLongPressPreserved() {
  HostHarness host;
  // JS-thread Pan (actionType = 4 -> deviceEvents)
  host.gestures.createHandler(10, "Pan", GestureConfig{});
  host.gestures.attachHandler(10, 200, 4);

  auto begin = host.gestures.processPointer({{200}, 0.0f, 0.0f, kPhaseBegin, 10.0});
  assert(begin.deviceEvents.size() == 1);
  assert(begin.deviceEvents[0].eventName == "onGestureHandlerStateChange");

  auto m1 = host.gestures.processPointer({{200}, 10.0f, 0.0f, kPhaseMove, 12.0});
  assert(m1.deviceEvents.size() == 1); // kActive state change only
  assert(m1.deviceEvents[0].eventName == "onGestureHandlerStateChange");

  auto m2 = host.gestures.processPointer({{200}, 45.0f, 5.0f, kPhaseMove, 14.0});
  assert(m2.deviceEvents.empty());

  auto tick = host.gestures.processPointer({{}, 0.0f, 0.0f, kPhaseTick, 16.0});
  assert(tick.deviceEvents.size() == 1);
  assert(tick.deviceEvents[0].eventName == "onGestureHandlerEvent");
  assert(std::fabs(tick.deviceEvents[0].payload.translationX - 45.0f) < 0.001f);

  // Tap still emits active + event + end immediately on Phase::End.
  host.gestures.createHandler(11, "Tap", GestureConfig{});
  host.gestures.attachHandler(11, 201, 1);
  host.gestures.processPointer({{201}, 5.0f, 5.0f, kPhaseBegin, 20.0});
  auto tapEnd = host.gestures.processPointer({{201}, 6.0f, 5.0f, kPhaseEnd, 40.0});
  assert(tapEnd.viewEvents.size() == 3);
  assert(tapEnd.viewEvents[0].payload.state == kActive);
  assert(tapEnd.viewEvents[1].eventType == "topGestureHandlerEvent");
  assert(tapEnd.viewEvents[2].payload.state == kEnd);

  // LongPress activates on phase == 4 after minDurationMs.
  host.gestures.createHandler(12, "LongPress", GestureConfig{});
  host.gestures.attachHandler(12, 202, 1);
  host.gestures.processPointer({{202}, 5.0f, 5.0f, kPhaseBegin, 100.0});
  auto lpEarly = host.gestures.processPointer({{}, 5.0f, 5.0f, kPhaseTick, 400.0});
  assert(lpEarly.viewEvents.empty());
  auto lpReady = host.gestures.processPointer({{}, 5.0f, 5.0f, kPhaseTick, 650.0});
  assert(lpReady.viewEvents.size() == 1);
  assert(lpReady.viewEvents[0].payload.state == kActive);
}

void testReentrantFlushAndPendingWorkCombination() {
  HostHarness host;
  host.reentrantFlushOnce = true;

  host.scheduler.setPendingRafCount(1);
  assert(host.totalPendingWork() == 1);

  host.scheduler.requestFlush();
  assert(host.totalPendingWork() == 2);
  assert(host.anyFrameRequested());

  // Clearing RAF count while pendingFlush_ is still true must keep pendingWork == 1.
  host.scheduler.setPendingRafCount(0);
  assert(host.totalPendingWork() == 1);

  // Frame 1: runs afterFrame, which re-entrantly calls requestFlush().
  host.runHostFrame(16.0);
  assert(host.performOperationsCalls == 1);
  assert(host.anyFrameRequested());
  assert(host.totalPendingWork() == 1);

  // Frame 2: drains re-entrant flush and stops requesting frames.
  host.runHostFrame(32.0);
  assert(host.performOperationsCalls == 2);
  assert(!host.anyFrameRequested());
  assert(host.totalPendingWork() == 0);
}

void testQueuedUIJobsPreventPrematureIdleStop() {
  HostHarness host;
  host.hasQueuedUIJobs = true;
  host.scheduler.noteUIJobScheduled();
  assert(host.anyFrameRequested());

  // If a UI job was still pending after callbacks/afterFrame, keep frames on.
  host.runHostFrame(16.0);
  assert(host.anyFrameRequested());

  // Once preFrame drains the queued UI job, frames turn off.
  host.runHostFrame(32.0, false, [&host]() { host.hasQueuedUIJobs = false; });
  assert(!host.anyFrameRequested());
}

void testTeardownAndDropSafety() {
  HostHarness host;
  host.gestures.createHandler(1, "Pan", GestureConfig{});
  host.gestures.attachHandler(1, 100, 1);
  host.sendPointer({{100}, 0.0f, 0.0f, kPhaseBegin, 10.0});
  host.sendPointer({{100}, 20.0f, 0.0f, kPhaseMove, 12.0});
  assert(host.anyFrameRequested());
  assert(host.totalPendingWork() >= 1);

  // Dropping a Pan handler with a coalesced move clears its pending work & frame demand.
  host.gestures.dropHandler(1);
  assert(host.pendingWorkByOwner.find("gesture-handler") ==
         host.pendingWorkByOwner.end());
  assert(!host.frameDemandByOwner["gesture-handler"]);

  // Shutting down worklets scheduler clears pending work, frame demand, and ignores later calls.
  int callbackCalls = 0;
  host.scheduler.requestAnimationFrame([&callbackCalls](double) { ++callbackCalls; });
  host.scheduler.requestFlush();
  host.scheduler.shutdown();

  assert(!host.anyFrameRequested());
  assert(host.totalPendingWork() == 0);

  host.scheduler.requestFlush();
  host.scheduler.requestAnimationFrame([&callbackCalls](double) { ++callbackCalls; });
  host.runHostFrame(32.0);
  assert(callbackCalls == 0);
  assert(host.performOperationsCalls == 0);
  assert(!host.anyFrameRequested());
  assert(host.totalPendingWork() == 0);

  // Disabling a Pan handler mid-drag clears pendingMove and frame demand.
  HostHarness host2;
  host2.gestures.createHandler(2, "Pan", GestureConfig{});
  host2.gestures.attachHandler(2, 101, 1);
  host2.sendPointer({{101}, 0.0f, 0.0f, kPhaseBegin, 10.0});
  host2.sendPointer({{101}, 20.0f, 0.0f, kPhaseMove, 12.0});
  assert(host2.frameDemandByOwner["gesture-handler"]);
  GestureConfig disabled;
  disabled.enabled = false;
  host2.gestures.setConfig(2, disabled);
  assert(!host2.frameDemandByOwner["gesture-handler"]);
  assert(host2.pendingWorkByOwner.find("gesture-handler") ==
         host2.pendingWorkByOwner.end());
}

void testMultiFrameBurstCoalescesFlushCount() {
  HostHarness host;
  host.gestures.createHandler(1, "Pan", GestureConfig{});
  host.gestures.attachHandler(1, 100, 1);

  host.sendPointer({{100}, 0.0f, 0.0f, kPhaseBegin, 100.0});
  for (int i = 1; i <= 10; ++i) {
    host.sendPointer(
        {{100}, static_cast<float>(i * 10), 0.0f, kPhaseMove, 100.0 + i});
  }
  assert(host.workletUpdates == 0);
  assert(host.performOperationsCalls == 0);

  host.runHostFrame(116.0);
  assert(host.workletUpdates == 1);
  assert(host.performOperationsCalls == 1);
  assert(std::fabs(host.latestCommittedTranslationX - 100.0f) < 0.001f);

  for (int i = 11; i <= 20; ++i) {
    host.sendPointer(
        {{100}, static_cast<float>(i * 10), 0.0f, kPhaseMove, 110.0 + i});
  }
  assert(host.workletUpdates == 1);
  assert(host.performOperationsCalls == 1);

  host.runHostFrame(132.0);
  assert(host.workletUpdates == 2);
  assert(host.performOperationsCalls == 2);
  assert(std::fabs(host.latestCommittedTranslationX - 200.0f) < 0.001f);
  assert(!host.anyFrameRequested());
  assert(host.totalPendingWork() == 0);
}

void testReloadOverlapPreservesActiveOwnerDemandAndAfterFrame() {
  bool hostFramesRequested = false;
  uint64_t hostPendingWork = 0;
  uint64_t activeGeneration = 0;

  auto makeHooks = [&](uint64_t generation) {
    return FrameScheduler::Hooks{
        .setFramesRequested =
            [&, generation](bool needed) {
              if (activeGeneration == generation) {
                hostFramesRequested = needed;
              }
            },
        .reportPendingWork =
            [&, generation](uint64_t count) {
              if (activeGeneration == generation) {
                hostPendingWork = count;
              }
            },
        .hasPendingUIJobs = []() { return false; },
        .isPendingWorkReportingEnabled = []() { return true; },
    };
  };

  // Generation 1 (W1 + R1) becomes active and requests frames.
  const uint64_t gen1 = ++activeGeneration;
  FrameScheduler w1(makeHooks(gen1));
  int r1Flushes = 0;
  const uint64_t r1Token = w1.setAfterFrame([&]() { ++r1Flushes; });
  w1.requestFlush();
  assert(hostFramesRequested);
  assert(hostPendingWork == 1);

  // Reload installs Generation 2 (W2 + R2) before W1/R1 finish destroying.
  const uint64_t gen2 = ++activeGeneration;
  hostPendingWork = 0;
  hostFramesRequested = false;
  FrameScheduler w2(makeHooks(gen2));
  int r2Flushes = 0;
  const uint64_t r2Token = w2.setAfterFrame([&]() { ++r2Flushes; });
  w2.requestFlush();
  assert(hostFramesRequested);
  assert(hostPendingWork == 1);

  // Even a stale token clear against W2 cannot clobber R2's afterFrame.
  w2.clearAfterFrame(r1Token + 999);
  // Stale R1 teardown clears only its own registration on W1.
  w1.clearAfterFrame(r1Token);
  // Stale W1 teardown must not clear W2's global host frame demand or pending work.
  w1.shutdown();
  assert(hostFramesRequested);
  assert(hostPendingWork == 1);

  // W2 still runs R2's afterFrame and drains cleanly.
  w2.runFrame(
      nullptr,
      [](std::function<void(double)>& cb) { cb(16.0); },
      [](std::function<void()>& after) { after(); });
  assert(r1Flushes == 0);
  assert(r2Flushes == 1);
  assert(!hostFramesRequested);
  assert(hostPendingWork == 0);

  // Active R2 clearAfterFrame removes its own callback cleanly.
  w2.clearAfterFrame(r2Token);
  w2.requestFlush();
  w2.runFrame(
      nullptr,
      [](std::function<void(double)>& cb) { cb(32.0); },
      [](std::function<void()>& after) { after(); });
  assert(r2Flushes == 1);
}

void testTwoIndependentInstancesDoNotInterfere() {
  HostHarness a;
  HostHarness b;
  a.gestures.createHandler(1, "Pan", GestureConfig{});
  a.gestures.attachHandler(1, 100, 1);
  b.gestures.createHandler(1, "Pan", GestureConfig{});
  b.gestures.attachHandler(1, 100, 1);

  a.sendPointer({{100}, 0.0f, 0.0f, kPhaseBegin, 10.0});
  a.sendPointer({{100}, 50.0f, 0.0f, kPhaseMove, 12.0});
  assert(a.anyFrameRequested());
  assert(!b.anyFrameRequested());

  a.runHostFrame(16.0);
  assert(a.performOperationsCalls == 1);
  assert(b.performOperationsCalls == 0);
}

} // namespace

int main() {
  testRapidPanMovesCoalesceToSingleFrameWithLatestCoords();
  testMultiFrameBurstCoalescesFlushCount();
  testImmediateTerminalFlushOnEnd();
  testImmediateTerminalFlushOnCancel();
  testJsThreadPanCoalescingAndTapAndLongPressPreserved();
  testReentrantFlushAndPendingWorkCombination();
  testQueuedUIJobsPreventPrematureIdleStop();
  testTeardownAndDropSafety();
  testReloadOverlapPreservesActiveOwnerDemandAndAfterFrame();
  testTwoIndependentInstancesDoNotInterfere();
  std::cout << "ok\n";
  return 0;
}
`;

function findCppCompiler() {
  for (const candidate of ['c++', 'clang++', 'g++']) {
    try {
      execFileSync(candidate, ['--version'], { stdio: 'ignore' });
      return { kind: 'posix', command: candidate };
    } catch {
      // try next
    }
  }
  if (process.platform === 'win32') {
    try {
      execFileSync('cl', [], { stdio: 'ignore' });
      return { kind: 'msvc', command: 'cl' };
    } catch {
      // fall through
    }
  }
  throw new Error(
    process.platform === 'win32'
      ? 'No C++ compiler found in PATH (tried c++, clang++, g++, cl)'
      : 'No C++ compiler found in PATH (tried c++, clang++, g++)',
  );
}

describe('frame-coalesced flush and pan gesture engine (native C++)', () => {
  test('passes all coalescing, ordering, idle-stop, re-entrancy, and teardown invariants', () => {
    const compiler = findCppCompiler();
    const tmpDir = fs.mkdtempSync(
      path.join(os.tmpdir(), 'gpui-frame-coalesce-'),
    );
    try {
      const srcPath = path.join(tmpDir, 'test.cpp');
      const binPath = path.join(
        tmpDir,
        process.platform === 'win32' ? 'test.exe' : 'test',
      );
      fs.writeFileSync(srcPath, CPP_TEST_SOURCE, 'utf8');
      const args =
        compiler.kind === 'msvc'
          ? [
              '/nologo',
              '/std:c++20',
              '/EHsc',
              '/W4',
              '/WX',
              `/I${workletsCppDir}`,
              `/I${gestureCppDir}`,
              srcPath,
              `/Fo:${path.join(tmpDir, 'test.obj')}`,
              `/Fe:${binPath}`,
            ]
          : [
              '-std=c++20',
              '-Wall',
              '-Wextra',
              '-Werror',
              `-I${workletsCppDir}`,
              `-I${gestureCppDir}`,
              srcPath,
              '-o',
              binPath,
            ];
      execFileSync(compiler.command, args, { stdio: 'pipe' });
      const output = execFileSync(binPath, [], { encoding: 'utf8' });
      expect(output.trim()).toBe('ok');
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
