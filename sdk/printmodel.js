// Print-dialog decisions are shared with the native model. Older hosts keep the
// original calculation until they can provide the printDialog launcher operation.
const MEDIA = { a4: 'iso_a4_210x297mm', letter: 'na_letter_8.5x11in', legal: 'na_legal_8.5x14in', a5: 'iso_a5_148x210mm' };
const LETTER = new Set(['US', 'CA', 'MX', 'PH', 'CO', 'VE', 'CL', 'CR', 'GT', 'PR', 'SV', 'NI', 'PA', 'DO']);
let native, nativeOptions = false, nativeOptionState = false, nativePreview = false, nativePreviewRender = false, nativePreviewNavigation = false, nativePrinters = false, nativeSubmit = false, nativeSave = false, nativeOpenPath = false, nativeOpenBlob = false, nativePrepare = false, nativePrepareDocument = false, nativeFrame = false, nativeResidentDocument = false, nativeResidentOptions = false, nativeResidentFeedback = false, nativeAppearance = false, nativeLabels = false, nativeDefaults = false, nativeDefaultName = false, nativeCompletion = false;
function request(cmd, input = {}) {
  if (native === undefined) {
    try { const caps=lord.launcher.request(JSON.stringify({ op:'printDialog', cmd:'capabilities' }));
      native=!!caps?.supported; nativeOptions=!!caps?.nativeOptions; nativeOptionState=!!caps?.nativeOptionState;
      nativePreview=!!caps?.nativePreview; nativePreviewRender=!!caps?.nativePreviewRender; nativePreviewNavigation=!!caps?.nativePreviewNavigation; nativePrinters=!!caps?.nativePrinters; nativeSubmit=!!caps?.nativeSubmit; nativeSave=!!caps?.nativeSave; nativeOpenPath=!!caps?.nativeOpenPath; nativeOpenBlob=!!caps?.nativeOpenBlob; nativePrepare=!!caps?.nativePrepare; nativePrepareDocument=!!caps?.nativePrepareDocument; nativeFrame=!!caps?.nativeFrame; nativeResidentDocument=!!caps?.nativeResidentDocument; nativeResidentOptions=!!caps?.nativeResidentOptions; nativeResidentFeedback=!!caps?.nativeResidentFeedback; nativeAppearance=!!caps?.nativeAppearance; nativeLabels=!!caps?.nativeLabels; nativeDefaults=!!caps?.nativeDefaults; nativeDefaultName=!!caps?.nativeDefaultName; nativeCompletion=!!caps?.nativeCompletion; }
    catch (_) { native = false; }
  }
  if (!native) return null;
  const result=lord.launcher.request(JSON.stringify({ op:'printDialog', cmd, ...input }));
  if (result?.error) throw new Error(`printDialog: ${result.error}`);
  return result;
}
export function nativePrintOptions() {
  if (native === undefined) request('capabilities');
  return nativeOptions;
}
export function nativePrintOptionState() {
  if (native === undefined) request('capabilities');
  return nativeOptionState;
}
export function nativePrintPreview() {
  if (native === undefined) request('capabilities');
  return nativePreview;
}
export function nativePrintPreviewRender() {
  if (native === undefined) request('capabilities');
  return nativePreview && nativePreviewRender;
}
export function nativePrintPreviewNavigation() {
  if (native === undefined) request('capabilities');
  return nativePreview && nativePreviewRender && nativePreviewNavigation;
}
export function nativePrintPrinters() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativeOptionState && nativePrinters;
}
export function nativePrintSubmit() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativeOptionState && nativeSubmit;
}
export function nativePrintSave() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativeOptionState && nativeSave;
}
export function nativePrintOpenPath() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativePreview && nativePreviewRender && nativeOpenPath;
}
export function nativePrintOpenBlob() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativePreview && nativePreviewRender && nativeOpenBlob;
}
export function nativePrintPrepare() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativePreview && nativePreviewRender && nativePrepare;
}
export function nativePrintPrepareDocument() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativePreview && nativePreviewRender && nativePrepareDocument;
}
export function nativePrintFrame() {
  if (native === undefined) request('capabilities');
  return nativeOptions && nativePreview && nativePreviewRender && nativePreviewNavigation && nativeFrame;
}
export function nativePrintResidentDocument() {
  if (native === undefined) request('capabilities');
  return nativePrintFrame() && nativeOptionState && nativeSubmit && nativeSave && nativeResidentDocument;
}
export function nativePrintResidentOptions() {
  if (native === undefined) request('capabilities');
  return nativePrintResidentDocument() && nativeResidentOptions;
}
export function nativePrintResidentFeedback() {
  if (native === undefined) request('capabilities');
  return nativePrintResidentOptions() && nativeResidentFeedback;
}
export function nativePrintAppearance() {
  if (native === undefined) request('capabilities');
  return nativePrintFrame() && nativeAppearance;
}
export function nativePrintLabels() {
  if (native === undefined) request('capabilities');
  return nativePrintFrame() && nativeLabels;
}
export function nativePrintDefaults() {
  if (native === undefined) request('capabilities');
  return nativePrintResidentOptions() && nativeDefaults;
}
export function nativePrintDefaultName() {
  if (native === undefined) request('capabilities');
  return nativePrintFrame() && nativePrintSave() && nativeDefaultName;
}
export function nativePrintCompletion() {
  if (native === undefined) request('capabilities');
  return nativePrintResidentFeedback() && nativeCompletion;
}
export function defaultPaper(region) {
  return request('defaultPaper',{region})?.paper || (LETTER.has(String(region || '').split('_')[1] || '') ? 'letter' : 'a4');
}
function pagesFor(s, n) {
  const out = [];
  for (const part of String(s).split(',')) {
    const m = /^\s*(\d+)\s*(?:-\s*(\d+))?\s*$/.exec(part);
    if (!m) { if (part.trim()) return null; continue; }
    const a = Number(m[1]), b = m[2] ? Number(m[2]) : a;
    if (a < 1 || b < a) return null;
    for (let p = a; p <= Math.min(b, n); p++) out.push(p - 1);
  }
  return out;
}
export function printPlan(input) {
  const nativePlan=request('plan',input);
  if (nativePlan) return nativePlan;
  const { range, pagesText, count, printer, title, copies, color, paper, duplex }=input;
  const pages=range === 'some' ? pagesFor(pagesText, count) : null;
  const badPages=range === 'some' && (!pages || !pages.length);
  const hasColor=printer ? printer.color || (printer.colorModes || []).includes('color') : true;
  const hasDuplex=!!printer && (printer.sides || []).some((s) => s.startsWith('two-sided'));
  const options={name:title || '', copies, color:hasColor ? color : 'monochrome', media:MEDIA[paper]};
  if (pages) options.pages=pagesText;
  if (hasDuplex) options.sides=duplex;
  return {pages,badPages,hasColor,hasDuplex,options};
}
export const PAPERS = Object.keys(MEDIA);
