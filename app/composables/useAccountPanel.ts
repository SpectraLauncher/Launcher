export type PeopleView =
  | { kind: 'person', id: string }
  | { kind: 'group', id: string }
  | { kind: 'chats' | 'newGroup' | 'inbox' | 'add' | 'me' | 'signIn' }

/** What the panel beside the people rail shows; nothing while it is closed. */
export const useAccountPanel = () => {
  const view = useState<PeopleView | null>('account-panel-view', () => null)

  const shows = (v: PeopleView) =>
    view.value?.kind === v.kind && (!('id' in v) || (view.value as { id?: string }).id === v.id)

  return {
    view,
    isOpen: computed(() => view.value !== null),
    shows,
    open: (v: PeopleView) => { view.value = v },
    close: () => { view.value = null },
    toggle: (v: PeopleView) => { view.value = shows(v) ? null : v },
  }
}
