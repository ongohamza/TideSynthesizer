//! Native scene layouts: where the preset browser sits and how the shared SYNTH
//! panels are arranged.
//!
//! Every scene reuses the exact shell/control identities and the same shared
//! panel builders (`pages::osc_panel`, `filter_panel`, ...); a scene only picks
//! an arrangement. No scene instantiates another engine or copies the parameter
//! model. Arrangements mirror the reference scene images in the handoff pack.

use super::model::SceneId;

/// Where the preset browser lives in the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserPlacement {
    /// Horizontal strip under the navigation (Midnight Matrix, Deep Current,
    /// Violet Performance).
    TopStrip,
    /// Vertical sidebar on the left (Graphite Studio, Amber Instrument, Copper
    /// Rack, Silver Signal).
    LeftSidebar,
    /// Vertical sidebar on the right (Ivory Console, Polar Precision, Slate
    /// Workbench).
    RightSidebar,
}

/// The SYNTH page arrangement of shared panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynthArrangement {
    /// OSC A/B row, FILTER/ENV/LFO row, FX strip with macros beside it.
    Classic,
    /// Left OSC column, center FILTER + ENV/LFO + FX row, macro row.
    OscColumnCenterStack,
    /// OSC A/B + FILTER row, ENV/LFO + FX stack row, macro row.
    OscRowFilterRight,
    /// Left OSC column, right FILTER/ENV/LFO column, FX row, macro row.
    OscColumnRightColumn,
    /// Macro row on top, FILTER + OSC A/B row, ENV/LFO row, FX row.
    MacroTopFilterLeft,
    /// OSC/ENV/FILTER columns with a macro column on the right.
    MacroColumnRight,
    /// OSC + FILTER row, ENV/LFO + macro column row, stacked FX rows.
    FxRowsMacroColumn,
    /// Macro column on the left, OSC column + ENV/LFO center, FILTER + FX stack
    /// right.
    MacroColumnLeft,
    /// OSC A/B + ENV/LFO row, FILTER + FX strip row, macro row.
    OscRowEnvLfo,
    /// Tall FILTER column left, OSC column right, ENV/LFO/MACROS row, FX row.
    FilterLeftOscColumn,
}

/// The native layout of one scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneLayout {
    pub browser: BrowserPlacement,
    pub synth: SynthArrangement,
}

impl SceneId {
    pub fn layout(self) -> SceneLayout {
        match self {
            // 01 Graphite Studio: left browser; OSC A/B + FILTER row; ENV/LFO +
            // FX stack row; macro row.
            SceneId::GraphiteStudio => SceneLayout {
                browser: BrowserPlacement::LeftSidebar,
                synth: SynthArrangement::OscRowFilterRight,
            },
            // 02 Ivory Console: right browser; left OSC column; center
            // FILTER/ENV/LFO; FX row; macro row.
            SceneId::IvoryConsole => SceneLayout {
                browser: BrowserPlacement::RightSidebar,
                synth: SynthArrangement::OscColumnCenterStack,
            },
            // 03 Midnight Matrix: top browser strip; classic rows.
            SceneId::MidnightMatrix => SceneLayout {
                browser: BrowserPlacement::TopStrip,
                synth: SynthArrangement::Classic,
            },
            // 04 Amber Instrument: left browser; left OSC column; right
            // FILTER/ENV/LFO column; FX row; macro row.
            SceneId::AmberInstrument => SceneLayout {
                browser: BrowserPlacement::LeftSidebar,
                synth: SynthArrangement::OscColumnRightColumn,
            },
            // 05 Polar Precision: right browser; macro row on top; FILTER + OSC
            // row; ENV/LFO row; FX row.
            SceneId::PolarPrecision => SceneLayout {
                browser: BrowserPlacement::RightSidebar,
                synth: SynthArrangement::MacroTopFilterLeft,
            },
            // 06 Deep Current: top browser strip; three columns plus a macro
            // column on the right.
            SceneId::DeepCurrent => SceneLayout {
                browser: BrowserPlacement::TopStrip,
                synth: SynthArrangement::MacroColumnRight,
            },
            // 07 Copper Rack: left browser; OSC + FILTER row; ENV/LFO + macro
            // column row; stacked FX rows.
            SceneId::CopperRack => SceneLayout {
                browser: BrowserPlacement::LeftSidebar,
                synth: SynthArrangement::FxRowsMacroColumn,
            },
            // 08 Violet Performance: top browser strip; macro column left; OSC
            // column + ENV/LFO center; FILTER + FX stack right.
            SceneId::VioletPerformance => SceneLayout {
                browser: BrowserPlacement::TopStrip,
                synth: SynthArrangement::MacroColumnLeft,
            },
            // 09 Slate Workbench: right browser; OSC + ENV/LFO row; FILTER + FX
            // strip row; macro row.
            SceneId::SlateWorkbench => SceneLayout {
                browser: BrowserPlacement::RightSidebar,
                synth: SynthArrangement::OscRowEnvLfo,
            },
            // 10 Silver Signal: left browser; tall FILTER column + OSC column;
            // ENV/LFO/MACROS row; FX row.
            SceneId::SilverSignal => SceneLayout {
                browser: BrowserPlacement::LeftSidebar,
                synth: SynthArrangement::FilterLeftOscColumn,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_has_a_distinct_layout() {
        let mut seen: Vec<SceneLayout> = Vec::new();
        for scene in SceneId::ALL {
            let layout = scene.layout();
            assert!(
                !seen.contains(&layout),
                "{} repeats the layout of an earlier scene",
                scene.id()
            );
            seen.push(layout);
        }
        assert_eq!(seen.len(), 10);
    }

    #[test]
    fn browser_placements_cover_all_three_forms() {
        let mut placements: Vec<BrowserPlacement> = Vec::new();
        for scene in SceneId::ALL {
            let p = scene.layout().browser;
            if !placements.contains(&p) {
                placements.push(p);
            }
        }
        assert_eq!(placements.len(), 3);
    }
}