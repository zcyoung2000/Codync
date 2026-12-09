import { array, object, string, type JsonObject } from "../contracts";

type Login = { backend: string; loginProfile: string | null };
type Choice = { value: string; title: string; backend: string; loginProfile: string | null };
const key = (login: Login) => JSON.stringify([login.backend, login.loginProfile]);
const fallbackLogin = (value: unknown): Login => ({ backend: string(object(value).backend), loginProfile: string(object(value).loginProfile) || null });

export function botFallbackChoices(hello: JsonObject, draft: JsonObject, index: number, own: JsonObject | null = null): Choice[] {
  const fallbacks = array(draft.fallbacks).map(object);
  const current = fallbacks[index] ?? {};
  const currentLogin = fallbackLogin(current);
  const taken = [fallbackLogin(draft), ...fallbacks.filter((_, row) => row !== index).map(fallbackLogin)];
  const backends = array(hello.backends).map(object);
  const choices = backends.flatMap(backend => {
    const backendId = string(backend.id);
    if (!backendId) return [];
    const profiles = array(backend.loginProfiles).map(object).filter(profile => !!string(profile.id) && profile.signedIn === true);
    const logins: (string | null)[] = [null, ...profiles.map(profile => string(profile.id))];
    return logins.filter(loginProfile => !taken.some(item => item.backend === backendId && item.loginProfile === loginProfile))
      .map(loginProfile => {
        const profile = profiles.find(item => item.id === loginProfile);
        const name = `${string(backend.name, backendId)}${backend.available === true ? "" : "（未安装）"}`;
        return { value: key({ backend: backendId, loginProfile }), title: profile ? `${name} · ${string(profile.name, string(profile.id))}` : name, backend: backendId, loginProfile };
      });
  });
  if (currentLogin.backend && !choices.some(choice => choice.value === key(currentLogin))) {
    const backend = backends.find(row => row.id === currentLogin.backend);
    const profile = array(backend?.loginProfiles).map(object).find(row => row.id === currentLogin.loginProfile);
    choices.unshift({ value: key(currentLogin), title: `${string(backend?.name, currentLogin.backend)} · ${string(profile?.name, "默认身份")}（保留当前身份）`, ...currentLogin });
    if (!profile && currentLogin.loginProfile) choices[0].title = `${string(backend?.name, currentLogin.backend)} · ${currentLogin.loginProfile}（保留当前身份）`;
  }
  const cached = fallbackLogin(own);
  if (cached.backend && !taken.some(item => key(item) === key(cached)) && !choices.some(choice => choice.value === key(cached))) {
    const backend = backends.find(row => row.id === cached.backend);
    const profile = array(backend?.loginProfiles).map(object).find(row => row.id === cached.loginProfile);
    choices.push({ value: key(cached), title: `${string(backend?.name, cached.backend)} · ${string(profile?.name, cached.loginProfile ?? "默认身份")}（先前身份）`, ...cached });
  }
  return choices;
}

export function pickBotFallback(draft: JsonObject, hello: JsonObject, index: number, value: string, own: JsonObject | null) {
  const fallbacks = array(draft.fallbacks).map(object);
  const current = fallbacks[index];
  if (!current) return null;
  const choice = botFallbackChoices(hello, draft, index, own).find(item => item.value === value);
  const taken = [fallbackLogin(draft), ...fallbacks.filter((_, row) => row !== index).map(fallbackLogin)];
  if (!choice || taken.some(item => key(item) === choice.value)) return null;
  if (current.backend === choice.backend) return { step: { ...current, loginProfile: choice.loginProfile }, own };
  const restore = own?.backend === choice.backend && !taken.some(item => key(item) === key(fallbackLogin(own)));
  const step = restore ? own! : { backend: choice.backend, model: null, modelOptions: {} };
  return { step: { ...step, loginProfile: choice.loginProfile }, own: restore ? null : own ?? current };
}

export function addBotFallback(draft: JsonObject, hello: JsonObject): JsonObject {
  const fallbacks = array(draft.fallbacks).map(object);
  if (fallbacks.length >= 3) return draft;
  const choices = botFallbackChoices(hello, draft, fallbacks.length);
  const backends = array(hello.backends).map(object);
  const choice = choices.find(item => backends.some(backend => backend.id === item.backend && backend.available === true)) ?? choices[0];
  if (!choice) return draft;
  return { ...draft, fallbacks: [...fallbacks, { backend: choice.backend, loginProfile: choice.loginProfile, model: null, modelOptions: {} }] };
}

export function moveBotFallback(draft: JsonObject, index: number, offset: number): JsonObject {
  const fallbacks = array(draft.fallbacks).map(object);
  const target = index + offset;
  if (index < 0 || index >= fallbacks.length || target < 0 || target >= fallbacks.length) return draft;
  const next = [...fallbacks];
  const [moved] = next.splice(index, 1);
  next.splice(target, 0, moved);
  return { ...draft, fallbacks: next };
}

export function removeBotFallback(draft: JsonObject, index: number): JsonObject {
  const fallbacks = array(draft.fallbacks).map(object);
  if (index < 0 || index >= fallbacks.length) return draft;
  return { ...draft, fallbacks: fallbacks.filter((_, row) => row !== index) };
}
