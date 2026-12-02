export const INSPECTION_BYTE_LIMIT = 16 * 1024 * 1024;

export const BUNDLED_FIXTURE_NAME = "inspection-header-fixture-v1.tosumu";

export function fixtureButtonState(button) {
  return {
    label: button.dataset.tosumuInspectionFixtureLabel,
    expectation: button.dataset.tosumuInspectionFixtureExpectation,
    url: button.dataset.tosumuInspectionFixtureUrl,
  };
}

export function selectedFileState(file) {
  if (!file) {
    return {
      canInspect: false,
      message: "Choose a database file to inspect its bounded header observation.",
    };
  }

  if (file.size > INSPECTION_BYTE_LIMIT) {
    return {
      canInspect: false,
      message: `Selected file is ${file.size} bytes; the browser boundary accepts at most ${INSPECTION_BYTE_LIMIT} bytes.`,
    };
  }

  return {
    canInspect: true,
    message: `Selected ${file.name} (${file.size} bytes). Ready for header-only inspection.`,
  };
}

export function bundledFixtureState() {
  return {
    canInspect: true,
    message: `Bundled ${BUNDLED_FIXTURE_NAME} is ready for header-only inspection.`,
  };
}

export async function fetchFixtureBytes(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Fixture request returned HTTP ${response.status}`);
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes.length > INSPECTION_BYTE_LIMIT) throw new Error("Fixture exceeds the inspection limit");
  return bytes;
}

export function setupPrefixExperiment(form, inspect) {
  const { lengthChoice, prediction } = form.elements;
  const submit = form.querySelector('[type="submit"]');
  const status = form.querySelector('[role="status"]');
  const details = form.querySelector("details");
  const raw = details.querySelector("pre");
  let revision = 0;

  function clear() {
    revision++;
    status.textContent = "";
    details.hidden = true;
    details.open = false;
    raw.textContent = "";
    submit.disabled = false;
  }
  form.addEventListener("reset", clear);
  form.addEventListener("change", clear);
  clear();
  form.addEventListener("submit", async event => {
    event.preventDefault();
    clear();
    const current = revision;
    submit.disabled = true;
    status.textContent = "Loading the fresh fixture…";
    try {
      const bytes = await fetchFixtureBytes("../../overrides/fixtures/" + BUNDLED_FIXTURE_NAME);
      if (current !== revision) return;
      const prefix = lengthChoice.value === "full" ? bytes : bytes.subarray(0, Number(lengthChoice.value));
      const response = JSON.parse(inspect(prefix));
      const result = response.outcome === "failure"
        ? response.error.code + " — " + response.error.message
        : `Header observation. The header declares ${response.observation.header.page_count} pages. Protected pages verified: ${response.observation.verification.pages_checked}.`;
      const guess = prediction.value ? "Your prediction: " + prediction.value + ". " : "";
      status.textContent = guess + `Submitted ${prefix.length} of ${bytes.length} bytes. ` + result;
      raw.textContent = JSON.stringify(response, null, 2);
      details.hidden = false;
    } catch (error) {
      if (current === revision) status.textContent = "Could not inspect the prefix: " + error.message;
    } finally {
      if (current === revision) submit.disabled = false;
    }
  });
}

export function setupComparison(form, inspect) {
  const submit = form.querySelector('[type="submit"]');
  const result = form.querySelector("[data-compare-result]");
  const status = form.querySelector("[data-compare-status]");
  let revision = 0;
  function clear() {
    revision++;
    result.replaceChildren();
    status.textContent = "";
    submit.disabled = false;
  }
  form.addEventListener("reset", clear);
  form.addEventListener("change", clear);
  clear();
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    clear();
    const current = revision;
    const prediction = form.elements.prediction.value;
    submit.disabled = true;
    status.textContent = "Inspecting both headers…";
    const responses = await Promise.all([BUNDLED_FIXTURE_NAME, "inspection-populated-fixture-v1.tosumu"].map(async name => {
      try {
        const bytes = await fetchFixtureBytes("../../overrides/fixtures/" + name);
        return JSON.parse(inspect(bytes));
      } catch (error) {
        return { loadError: error.message };
      }
    }));
    if (current !== revision) return;
    submit.disabled = false;
    const table = document.createElement("table");
    const titles = table.createTHead().insertRow();
    for (const title of ["Observation", "Store A", "Store B"]) {
      const th = document.createElement("th");
      th.scope = "col";
      th.textContent = title;
      titles.append(th);
    }
    const body = table.createTBody();
    const fields = [
      ["Input bytes", o => o.source.byte_count], ["Format version", o => o.header.format_version],
      ["Page size (bytes)", o => o.header.page_size], ["Declared pages", o => o.header.page_count],
      ["Root page", o => o.header.root_page],
    ];
    const complete = responses.every(r => r.observation);
    const rows = [["Result", responses.map(r => r.loadError || r.error?.code || "Header read")],
      ...fields.map(([label, read]) => [label, responses.map(r => r.observation ? read(r.observation) : "—")])];
    for (const [label, values] of rows) {
      const row = body.insertRow();
      const th = document.createElement("th");
      th.scope = "row";
      th.textContent = label;
      row.append(th);
      for (const value of values) row.insertCell().textContent = value;
    }
    result.append(table);
    if (complete) {
      const explanation = document.createElement("p");
      explanation.textContent = "Fixture setup: A is fresh and B contains records. The header reports page layout. It supplies no record count.";
      result.append(explanation);
    }
    responses.forEach((response, i) => {
      if (response.loadError) return;
      const details = document.createElement("details");
      const summary = document.createElement("summary");
      summary.textContent = `Store ${i === 0 ? "A" : "B"} inspection response`;
      const pre = document.createElement("pre");
      pre.textContent = JSON.stringify(response, null, 2);
      details.append(summary, pre);
      result.append(details);
    });
    status.textContent = (prediction ? `Your prediction: ${prediction}. ` : "") +
      (complete ? "Both headers inspected." : "Comparison incomplete. Review the individual results.");
  });
}


export function renderInspectionResponse(json) {
  const response = JSON.parse(json);
  if (response.outcome === "failure") {
    return [
      "BOUNDARY RESULT / REJECTED",
      `Code: ${response.error.code}`,
      `Status: ${response.error.status}`,
      `Reason: ${response.error.message}`,
      "",
      "The browser submitted opaque bytes. Tosumu rejected them before claiming a storage observation.",
      "",
      "RAW DTO",
      JSON.stringify(response, null, 2),
    ].join("\n");
  }

  const observation = response.observation;
  return [
    "BOUNDARY RESULT / HEADER OBSERVATION",
    `Input: ${observation.source.byte_count} bytes / ${observation.source.unlock_state.replaceAll("_", " ")}`,
    `Format: v${observation.header.format_version} / ${observation.header.page_size} byte pages`,
    `Container: ${observation.header.page_count} declared pages / root page ${observation.header.root_page}`,
    `Header: flags 0x${observation.header.flags.toString(16).padStart(4, "0")} / ${observation.header.keyslot_count} declared keyslots`,
    "",
    "NOT OBSERVED IN THIS BROWSER MODE",
    "- protected page integrity or decrypted records",
    "- B-tree contents or record count",
    "- WAL sidecars and provider-owned filesystem state",
    "- keyslot enumeration or protector unlock state",
    "",
    "RAW DTO",
    JSON.stringify(response, null, 2),
  ].join("\n");
}
