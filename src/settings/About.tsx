import type { SectionProps } from "./SettingsApp";

export function About({ info }: SectionProps) {
  return (
    <div className="section">
      <header>
        <h1>About Line to Ear</h1>
        <p className="lede">Highlight text. Hear it aloud. Version {info.version}.</p>
      </header>
      <div className="group">
        <h2>Open source</h2>
        <p className="prose">Line to Ear's source code is MIT licensed. It is built with Tauri, Rust, React and TypeScript.</p>
      </div>
      <div className="group prose">
        <h2>Voices and components</h2>
        <ul>
          <li>
            <strong>Kokoro 82M</strong> voice model by hexgrad — Apache-2.0. Downloaded on demand, not bundled.
          </li>
          <li>
            <strong>sherpa-onnx</strong> by k2-fsa (Apache-2.0) runs the model, using <strong>ONNX Runtime</strong> (MIT).
          </li>
          <li>
            <strong>espeak-ng</strong> (GPL-3.0-or-later) pronounces words missing from the Kokoro lexicon. Because it is statically linked through sherpa-onnx, binary releases of Line to Ear are
            distributed under the GPL-3.0; the source code itself remains MIT.
          </li>
          <li>
            <strong>Azure Speech</strong> is an optional Microsoft service used with your own key under your Azure agreement.
          </li>
        </ul>
        <p className="field-desc">Full details are in the README and THIRD-PARTY notices in the repository.</p>
      </div>
    </div>
  );
}
