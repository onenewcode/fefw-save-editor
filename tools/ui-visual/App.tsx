import { host, mount, signal } from "nsh";
import { Window } from "nsh/desktop";
import { FefwVisualHost } from "fefw-visual/native";

interface VisualParams {
  fixture?: string;
  lang?: string;
  theme?: string;
  saveDir?: string;
  screenshotDir?: string;
}

function App() {
  const params = (host.params ?? {}) as VisualParams;
  const closeRequest = signal(0);
  return (
    <Window
      id="main"
      title="FEFW Save Editor"
      closeOnPress={false}
      onClosePress={() => closeRequest.update((request) => (request + 1) >>> 0)}
    >
      <FefwVisualHost
        class="flex-1"
        fixture={params.fixture ?? "studio"}
        lang={params.lang ?? "en-US"}
        theme={params.theme ?? "system"}
        saveDir={params.saveDir}
        screenshotDir={params.screenshotDir}
        closeRequest={closeRequest()}
      />
    </Window>
  );
}

mount(App);
