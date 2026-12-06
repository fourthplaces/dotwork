import type { Recipe } from '@fourthplaces/machine';
import type { DotworkState } from '../../app/state.ts';
import type { DotworkEvent } from '../../app/events.ts';
import type { NoteItem, VariationChoice } from './state.ts';

function buildSeedNote(draft: DotworkState, projectId: string, at: string): NoteItem | null {
  const proj = draft.workspace.projects.find((p) => p.id === projectId);
  if (!proj?.pipeline) return null;
  const { sketch, illustration, illustrations } = proj.pipeline;
  const rawChoices =
    illustrations && illustrations.length > 0
      ? illustrations
      : illustration
        ? [{ label: proj.title, url: illustration }]
        : [];
  if (!sketch && rawChoices.length === 0) return null;

  const choices: VariationChoice[] = rawChoices.map((v, i) => ({
    id: `v${i + 1}`,
    label: v.label.replace(/^v\d+\s*·\s*/i, ''),
    url: v.url,
  }));
  const defaultChoice = !proj.pipeline.canvas
    ? (choices.find((c) => c.url === illustration)?.id ?? choices[0]?.id ?? null)
    : null;

  return {
    id: `seed-${projectId}`,
    projectId,
    entityId: null,
    isSeed: true,
    resolved: false,
    text: sketch ? 'Sketch' : proj.title,
    at,
    attachments: sketch
      ? [{ id: `sketch-${projectId}`, name: `${proj.title} sketch`, url: sketch, kind: 'image' }]
      : undefined,
    replies:
      choices.length > 0
        ? [
            {
              id: `seed-reply-${projectId}`,
              author: 'designer',
              text: choices.length > 1 ? 'Pick a direction:' : 'Study:',
              at,
              choices,
              selectedChoiceId: defaultChoice,
            },
          ]
        : [],
  };
}

function ensureProjectSeed(draft: DotworkState, projectId: string | null, at: string) {
  if (!projectId) return;
  const seedId = `seed-${projectId}`;
  if (draft.notes.items.some((n) => n.id === seedId)) return;
  const seed = buildSeedNote(draft, projectId, at);
  if (seed) draft.notes.items.unshift(seed);
}

export const notesReducer: Recipe<DotworkState, DotworkEvent> = (draft, event) => {
  const ns = draft.notes;
  switch (event.type) {
    case 'ui/appOpened': {
      ensureProjectSeed(draft, draft.workspace.openProjectId, event.at);
      return;
    }
    case 'ui/projectOpened': {
      ensureProjectSeed(draft, event.projectId, event.at);
      return;
    }
    case 'store/notesLoaded': {
      const incoming = event.items.filter((n) => !n.isSeed);
      const incomingIds = new Set(incoming.map((n) => n.id));
      const preserved = ns.items.filter((n) => n.isSeed || !incomingIds.has(n.id));
      const existingSeeds = preserved.filter((n) => n.isSeed);
      const inFlightOptimistic = preserved.filter((n) => !n.isSeed);
      ns.items = [...existingSeeds, ...incoming, ...inFlightOptimistic];
      ensureProjectSeed(draft, draft.workspace.openProjectId, event.at);
      return;
    }
    case 'ui/attachmentAdded': {
      ns.attachments.push({
        id: `att-${event.id}`,
        name: event.name,
        url: event.url,
        kind: event.kind,
      });
      return;
    }
    case 'ui/doodleSaved': {
      ns.attachments.push({
        id: `att-${event.id}`,
        name: event.title,
        url: event.dataUrl,
        kind: 'image',
      });
      return;
    }
    case 'ui/attachmentRemoved': {
      ns.attachments = ns.attachments.filter((a) => a.id !== event.attachmentId);
      return;
    }
    case 'ui/variationPicked': {
      const note = ns.items.find((n) => n.id === event.noteId);
      const reply = note?.replies.find((r) => r.id === event.replyId);
      if (reply && reply.choices?.some((c) => c.id === event.choiceId)) {
        const pid = draft.workspace.openProjectId;
        const proj = pid ? draft.workspace.projects.find((p) => p.id === pid) : null;
        reply.selectedChoiceId =
          proj?.pipeline?.canvas && event.choiceId !== 'crafted' && reply.selectedChoiceId === event.choiceId
            ? null
            : event.choiceId;
      }
      return;
    }
    case 'ui/pinSubmitted': {
      ns.items.push({
        id: `note-${event.id}`,
        projectId: event.projectId,
        entityId: event.entityId,
        stage: 'particles',
        pin: { x: event.x, y: event.y },
        isRule: event.isRule,
        resolved: false,
        text: event.text,
        at: event.at,
        replies: [],
      });
      return;
    }
    case 'ui/messageSubmitted': {
      if (!event.pinId) {
        ns.items.push({
          id: `note-${event.id}`,
          projectId: event.projectId,
          entityId: event.entityId,
          isRule: event.isRule,
          resolved: false,
          text: event.text,
          at: event.at,
          attachments: event.attachments,
          replies: [],
        });
      }
      ns.attachments = [];
      return;
    }
    case 'designer/turnFinished': {
      const note = ns.items.find((n) => n.id === event.noteId);
      if (note) {
        note.replies.push(event.reply);
        if (event.reply.author === 'designer' && note.pin) {
          note.resolved = true;
        }
      }
      return;
    }
  }
};
