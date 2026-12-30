// printdialog.jsx — the system print dialog (print.open in print.js). It is mounted by
// startShell, so any app uses it without drawing anything of its own. The preview is the same
// confined PDF reader (axia-doc): what you see is what is sent to CUPS.
import { useEffect, useMemo, useRef, useState } from 'react';
import { View, Text, addListener, mainBox } from '@lordos/runtime';
import { useStore } from './store.js';
import { useTheme } from './theme.js';
import { t, locale } from './i18n.js';
import { Button, Segmented, Stepper, TextInput, ScrollView } from './components.jsx';
import { print, printRequest, nativePrintError } from './print.js';
import { pdf } from './pdf.js';
import { DocImage, releaseImage, releaseBlob, saveBlob, makeTextPdf, makeImagePdf } from './doc.js';
import { defaultPaper, printPlan, PAPERS, nativePrintOptions, nativePrintOptionState, nativePrintPreview, nativePrintPreviewRender, nativePrintPreviewNavigation, nativePrintPrinters, nativePrintSubmit, nativePrintSave, nativePrintOpenPath, nativePrintOpenBlob, nativePrintPrepare, nativePrintPrepareDocument, nativePrintFrame, nativePrintResidentDocument, nativePrintResidentOptions, nativePrintResidentFeedback, nativePrintAppearance, nativePrintLabels, nativePrintDefaults, nativePrintDefaultName, nativePrintCompletion } from './printmodel.js';
import { NativeView } from './nativeview.js';

const PDF_DEST = '\u0000pdf';
const NATIVE_OPTIONS = { id:'shell:print-options', shell:true };
const NATIVE_PREVIEW = { id:'shell:print-preview', shell:true };
const NATIVE_DIALOG = { id:'shell:print-dialog', shell:true };
const NATIVE_DIALOG_APPEARANCE = { id:'shell:print-dialog', shell:true, appearanceSource:'native' };

function stateLabel(p) {
  if (!p) return '';
  if (p.state === 5) return t('print.state.stopped');
  if (p.state === 4) return t('print.state.printing');
  if (!p.accepting) return t('print.state.rejecting');
  return t('print.state.idle');
}

function Preview({ doc, pages, th }) {
  const [i, setI] = useState(0);
  const [img, setImg] = useState(null);
  const identity=useRef({doc:null,sequence:0});
  if (identity.current.doc !== doc) { identity.current.doc=doc; identity.current.sequence++; }
  const selection=pages?.length ? pages : null;
  const count=selection?.length || doc?.info.pages || 0;
  const page=count ? (selection ? selection[Math.min(i,count-1)] : Math.min(i,count-1)) : undefined;
  const renderNative=nativePrintPreviewRender() && Number.isInteger(doc?.sid) && doc.sid>0;
  const navigateNative=renderNative && nativePrintPreviewNavigation();
  useEffect(() => { setI(0); }, [doc, pages?.join(',')]);
  useEffect(() => {
    if (!doc || page == null || renderNative) return undefined;
    let alive = true, got = null;
    doc.render(page, 520, { prio: 8 }).then((r) => { if (alive) { got = r.image; setImg(r); } else releaseImage(r.image); }).catch(() => {});
    return () => { alive = false; if (got) releaseImage(got); };
  }, [doc, page, renderNative]);
  const size = doc?.info.sizes[page] || [595, 842];
  const W = 250, H = Math.round(W * size[1] / size[0]);
  const fit = H > 330 ? 330 / H : 1;
  if (nativePrintPreview()) return <NativeView manifest={NATIVE_PREVIEW} style={{width:280,...(navigateNative ? {} : {height:H*fit+46}),flex:0}}
    args={{document:identity.current.sequence,selection:pages,total:doc?.info.pages || 0,sizes:doc?.info.sizes || [],image:img?.image || 0,
      nativeRender:renderNative,nativeNavigation:navigateNative,sid:renderNative ? doc.sid : 0,
      theme:th,preparing:t('print.preparing')}} onEffect={event=>{if(event.kind!=='printPreviewPage')return false;setI(event.index);return true;}} />;
  return (
    <View style={{ width: 280, alignItems: 'center', gap: 8, paddingVertical: 10 }}>
      <View style={{ width: W * fit, height: H * fit, backgroundColor: '#ffffff', boxShadow: '0 4px 14px rgba(0,0,0,0.35)', border: `1px solid ${th.separator}` }}>
        {img && <DocImage image={img.image} style={{ width: W * fit, height: H * fit, objectFit: 'contain' }} />}
        {!img && <Text style={{ margin: 20, fontSize: 11, color: '#888', textAlign: 'center' }}>{t('print.preparing')}</Text>}
      </View>
      <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10, direction: 'ltr' }}>
        <View onClick={() => setI((v) => Math.max(0, v - 1))} style={{ paddingHorizontal: 8, opacity: i > 0 ? 1 : 0.3 }}><Text style={{ fontSize: 15, color: th.text }}>‹</Text></View>
        <Text style={{ fontSize: 11, color: th.textDim }}>{count ? t('print.pageOf', { page: i + 1, count }) : ''}</Text>
        <View onClick={() => setI((v) => Math.min(count - 1, v + 1))} style={{ paddingHorizontal: 8, opacity: i < count - 1 ? 1 : 0.3 }}><Text style={{ fontSize: 15, color: th.text }}>›</Text></View>
      </View>
    </View>
  );
}

function Row({ label, children, th }) {
  return (
    <View style={{ flexDirection: 'row', alignItems: 'center', gap: 10, minHeight: 30 }}>
      <Text style={{ width: 110, fontSize: 12, color: th.textDim, textAlign: 'end' }}>{label}</Text>
      <View style={{ flex: 1, flexDirection: 'row', alignItems: 'center', gap: 8 }}>{children}</View>
    </View>
  );
}

function Dialog({ req }) {
  return nativePrintAppearance() ? <DialogContent req={req} th={null} /> : <ThemedDialog req={req} />;
}
function ThemedDialog({ req }) {
  const th = useTheme();
  return <DialogContent req={req} th={th} />;
}
function DialogContent({ req, th }) {
  const src = req.source || {};
  const queryPrintersNative=nativePrintPrinters();
  const openPathNative=nativePrintOpenPath() && src.text == null && !src.image && !src.doc && typeof src.path === 'string' && !!src.path;
  const sourceSid=Number.isInteger(src.doc?.sid) && src.doc.sid>0 && src.doc.sid<=2147483647 ? src.doc.sid : 0;
  const prepareNative=(nativePrintPrepare() && (src.text != null || !!src.image)) ||
    (src.text == null && !src.image && !!sourceSid && nativePrintPrepareDocument());
  const openBlobNative=!prepareNative && nativePrintOpenBlob() && (src.text != null || !!src.image || !!src.doc);
  const residentDocument=nativePrintResidentDocument() && (openPathNative || prepareNative);
  const residentOptions=residentDocument && nativePrintResidentOptions();
  const nativeDefaults=residentOptions && nativePrintDefaults();
  const [printers, setPrinters] = useState(null);
  const [error, setError] = useState(null);
  const [dest, setDest] = useState(null);
  const [copies, setCopies] = useState(1);
  const [range, setRange] = useState('all');
  const [pagesText, setPagesText] = useState('');
  const [color, setColor] = useState('color');
  const [duplex, setDuplex] = useState('one-sided');
  const [paper, setPaper] = useState(() => nativeDefaults ? null : defaultPaper(locale.get().region));
  const [doc, setDoc] = useState(null);
  const [blob, setBlob] = useState(null);
  const [openBlob, setOpenBlob] = useState(null);
  const [busy, setBusy] = useState(false);
  const docRef = useRef(null), blobRef = useRef(null), pendingBlobRef = useRef(null), documentRevision = useRef(0);
  const residentFeedback=residentOptions && nativePrintResidentFeedback();
  const nativeCompletion=residentFeedback && nativePrintCompletion();
  const nativeAppearance=nativePrintAppearance();
  const nativeLabels=nativePrintLabels();
  const nativeDefaultName=nativePrintDefaultName();

  useEffect(() => {
    if (queryPrintersNative) return undefined;
    print.printers().then((r) => {
      setPrinters(r.printers);
      setDest(r.default && r.printers.some((p) => p.name === r.default) ? r.default : r.printers[0]?.name || PDF_DEST);
    }).catch((e) => { setPrinters([]); setDest(PDF_DEST); setError(previous => previous || (e.code === 'no-cups' ? t('print.noCups') : null)); });
  }, [queryPrintersNative]);

  // the PDF that will be printed (and the preview)
  const needsPaper = !!(src.text != null || src.image);
  useEffect(() => {
    if (openPathNative || prepareNative) return undefined;
    let alive = true;
    (async () => {
      let b = null;
      try {
        if (src.text != null) b = await makeTextPdf({ text: src.text, title: src.title || '', mono: !!src.mono, paper });
        else if (src.image) b = await makeImagePdf(src.image, { paper });
        else if (src.doc) b = await src.doc.blob();
        if (openBlobNative) {
          if (!Number.isInteger(b?.blob) || b.blob <= 0 || b.blob > 2147483647) throw new Error('invalid document blob');
          if (!alive) { releaseBlob(b.blob); return; }
          if (pendingBlobRef.current) releaseBlob(pendingBlobRef.current.blob);
          const next={blob:b.blob,token:++documentRevision.current};pendingBlobRef.current=next;setOpenBlob(next);
          return;
        }
        const d = await pdf.open(b ? { blob: b.blob } : src.path, { quick: false });
        if (!alive) { d.close(); if (b) releaseBlob(b.blob); return; }
        docRef.current?.close();
        if (blobRef.current) releaseBlob(blobRef.current);
        docRef.current = d;
        blobRef.current = b ? b.blob : null;
        setDoc(d);
        setBlob(b ? b.blob : null);
      } catch (e) { if (Number.isInteger(b?.blob) && b.blob > 0 && b.blob <= 2147483647) releaseBlob(b.blob); if (alive) setError(t('print.cantPrepare')); }
    })();
    return () => { alive = false; };
  }, [needsPaper ? paper : '',openPathNative,openBlobNative,prepareNative]);
  useEffect(() => () => { docRef.current?.close(); if (blobRef.current) releaseBlob(blobRef.current);
    if (pendingBlobRef.current && pendingBlobRef.current.blob !== blobRef.current) releaseBlob(pendingBlobRef.current.blob); }, []);

  const finish = (result) => { printRequest.set(null); req.resolve(result); };
  useEffect(() => addListener('keydown', (e) => { if (e.key === 'Escape') finish(null); }), []);

  const printer = printers?.find((p) => p.name === dest);
  const n = doc?.info.pages || 0;
  const { pages, badPages, hasColor, hasDuplex, options } = residentDocument ? {pages:null,badPages:false,hasColor:false,hasDuplex:false,options:null} : printPlan({ range, pagesText, count:n,
    printer, title:src.title || '', copies, color, duplex, paper });

  async function go(state = null) {
    const target=state?.dest ?? dest;
    const plan=state ? printPlan({ ...state, count:n, printer:printers?.find(p=>p.name===target), title:src.title || '' }) : {badPages,options};
    if (!doc || busy || plan.badPages) return;
    setBusy(true);
    try {
      if (target === PDF_DEST) {
        const dir = `${lord.fs.home()}/${['Documentos', 'Documents'].find((d) => { try { return lord.fs.stat(d).dir; } catch (e) { return false; } }) || ''}`.replace(/\/$/, '');
        const base = String(src.title || t('print.untitled')).replace(/\.[^.]+$/, '').replace(/[/\\\u0000-\u001f]/g, '_').slice(0, 80) || 'pdf';
        let name = `${base}.pdf`;
        for (let i = 2; i < 500; i++) { try { lord.fs.stat(`${dir}/${name}`); name = `${base} ${i}.pdf`; } catch (e) { break; } }
        const out = `${dir}/${name}`;
        if (blob) saveBlob(blob, out);
        else lord.fs.copy(src.path, out, false);
        finish({ saved: out });
        return;
      }
      const r = await print.submit(target, blob || src.path, plan.options);
      finish({ job: r.job, printer: target });
    } catch (e) {
      setBusy(false);
      setError(e.code === 'bad-pages' ? t('print.badPages') : t('print.failed', { error: e.message }));
    }
  }

  const destOptions = nativeLabels ? [] : [...(printers || []).map((p) => ({ id: p.name, label: p.info || p.name, sub: stateLabel(p) })), { id: PDF_DEST, label: t('print.saveAsPdf'), sub: '' }];
  const setters = {dest:setDest, copies:v=>setCopies(Number(v)), range:setRange, pagesText:setPagesText,
    color:setColor, duplex:setDuplex, paper:setPaper};
  const effect = (event) => {
    if (event.kind === 'printComplete') { finish(event.result); return true; }
    if (event.kind === 'printDocument') {
      const pending=pendingBlobRef.current;
      if (openBlobNative && (!pending || event.token !== pending.token)) return true;
      if (event.pending) {setDoc(null);if (prepareNative) setBlob(null);}
      else if (event.ok && Number.isInteger(event.sid) && event.sid>0 && event.info) {
        if (openBlobNative) {if (blobRef.current) releaseBlob(blobRef.current);blobRef.current=pending.blob;pendingBlobRef.current=null;setBlob(pending.blob);}
        if (prepareNative) setBlob(event.blob);
        setDoc({sid:event.sid,info:event.info});
      } else {
        if (openBlobNative) {releaseBlob(pending.blob);pendingBlobRef.current=null;if (blobRef.current) releaseBlob(blobRef.current);blobRef.current=null;setBlob(null);}
        setError(t('print.cantPrepare'));
      }
      return true;
    }
    if (event.kind === 'printPrinters') {
      const list=event.ok && Array.isArray(event.data?.printers) ? event.data.printers : [];
      setPrinters(list);
      setDest(event.ok && event.data?.default && list.some(p=>p.name===event.data.default) ? event.data.default : list[0]?.name || PDF_DEST);
      if (!event.ok) setError(previous => previous || (event.data?.error === 'no-cups' ? t('print.noCups') : null));
      return true;
    }
    if (event.kind === 'printSubmitStarted') { setBusy(true); return true; }
    if (event.kind === 'printSaveResult') {
      if (event.ok) finish({saved:event.data?.saved});
      else {setBusy(false);setError(t('print.failed',{error:nativePrintError(event.data?.error,event.data?.detail,true)}));}
      return true;
    }
    if (event.kind === 'printSubmitResult') {
      if (event.ok) finish({job:event.data?.job,printer:event.printer});
      else { setBusy(false); const code=event.data?.error;
        setError(code === 'bad-pages' ? t('print.badPages') : t('print.failed', {error:nativePrintError(code,event.data?.detail,event.client)})); }
      return true;
    }
    if (event.kind === 'printOptionState') {
      for (const [key,value] of Object.entries(event.state || {})) setters[key]?.(value);
      return true;
    }
    if (event.kind !== 'printOption') return false;
    if (event.field === 'cancel') finish(null);
    else if (event.field === 'go') go(event.state);
    else setters[event.field]?.(event.value);
    return true;
  };
  const names = nativeLabels ? null : Object.fromEntries(['printer','searching','stopped','printing','rejecting','idle','noCups','saveAsPdf','copies','pages',
    'range','color','colorOn','bw','bwOnly','duplex','oneSided','longEdge','shortEdge','paper','badPages','cancel','sending','save','print']
    .map(key=>[key,t(`print.${['stopped','printing','rejecting','idle'].includes(key) ? `state.${key}` : key}`)]));
  if (names) {names.allPages=t('print.allPages', {count:n});for (const key of PAPERS) names[key]=t(`print.paper.${key}`);}
  const optionArgs={...(nativeAppearance ? {} : {theme:th}),...(names ? {names} : {}),printers,dest,...(nativeDefaults ? {} : {copies,range,pagesText,color,duplex,paper}),hasColor,hasDuplex,badPages,error,busy,
    owned:nativePrintOptionState(),nativePrinters:queryPrintersNative,nativeSubmit:nativePrintSubmit(),nativeSave:nativePrintSave(),
    nativeOpenPath:openPathNative,nativeOpenBlob:openBlobNative,nativePrepare:prepareNative,
    prepareSource:prepareNative ? (src.text != null ? {kind:'text',text:src.text,title:src.title || '',mono:!!src.mono,...(nativeDefaults ? {} : {paper})} : src.image ? {kind:'image',path:src.image,...(nativeDefaults ? {} : {paper})} : {kind:'document',sid:sourceSid}) : null,
    documentBlob:openBlob?.blob || 0,documentToken:openBlob?.token || 0,documentReady:!!doc,documentSid:doc?.sid || 0,
    sourceBlob:blob || 0,sourcePath:src.path || '',count:n,title:src.title || '',...(nativeDefaultName ? {} : {untitled:t('print.untitled')})};
  if (nativePrintFrame()) return <NativeView manifest={nativeAppearance ? NATIVE_DIALOG_APPEARANCE : NATIVE_DIALOG} onEffect={effect} style={{position:'absolute',...mainBox()}}
    args={{...(nativeAppearance ? {} : {theme:th}),...(nativeLabels ? {nativeLabels:true,sourceTitle:src.title || ''} : {title:src.title ? t('print.titleOf',{title:src.title}) : t('print.title')}),residentDocument,residentOptions,residentFeedback,nativeDefaults,nativeDefaultName,nativeCompletion,options:optionArgs,
      preview:{document:doc?.sid || 0,selection:pages,total:n,sizes:doc?.info.sizes || [],nativeRender:true,nativeNavigation:true,
        sid:doc?.sid || 0,...(nativeAppearance ? {} : {theme:th}),...(nativeLabels ? {} : {preparing:t('print.preparing')})}}} />;
  return (
    <View style={{ position: 'absolute', ...mainBox(), backgroundColor: 'rgba(0,0,0,0.35)', alignItems: 'center', justifyContent: 'center' }}>
      <View style={{ width: 720, borderRadius: 14, backgroundColor: th.windowBg, border: `1px solid ${th.separator}`, boxShadow: '0 20px 50px rgba(0,0,0,0.5)', overflow: 'hidden' }}>
        <View style={{ height: 40, justifyContent: 'center', paddingHorizontal: 16 }}>
          <Text style={{ fontSize: 14, fontWeight: 700, color: th.text, whiteSpace: 'nowrap', overflow: 'hidden' }}>{src.title ? t('print.titleOf', { title: src.title }) : t('print.title')}</Text>
        </View>
        <View style={{ height: 1, backgroundColor: th.separator }} />
        <View style={{ flexDirection: 'row' }}>
          <View style={{ backgroundColor: th.mode === 'dark' ? 'rgba(0,0,0,0.2)' : 'rgba(0,0,0,0.04)' }}>
            <Preview doc={doc} pages={pages} th={th} />
          </View>
          {nativePrintOptions() ? <NativeView manifest={NATIVE_OPTIONS} onEffect={effect} args={optionArgs} /> : <View style={{ flex: 1, padding: 14, gap: 6 }}>
            <Row th={th} label={t('print.printer')}>
              <View style={{ flex: 1, height: 120, borderRadius: 7, border: `1px solid ${th.separator}`, backgroundColor: th.inputBg }}>
                <ScrollView style={{ flex: 1 }}>
                  {printers == null ? <Text style={{ margin: 8, fontSize: 12, color: th.textDim }}>{t('print.searching')}</Text>
                    : destOptions.map((o) => (
                      <View key={o.id} onClick={() => setDest(o.id)} style={{ flexDirection: 'row', alignItems: 'center', gap: 8, height: 28, paddingHorizontal: 8,
                        backgroundColor: dest === o.id ? th.accent : 'transparent' }}>
                        <Text style={{ fontSize: 13 }}>{o.id === PDF_DEST ? '📄' : '🖨'}</Text>
                        <Text style={{ flex: 1, fontSize: 12, color: dest === o.id ? '#fff' : th.text, whiteSpace: 'nowrap', overflow: 'hidden' }}>{o.label}</Text>
                        <Text style={{ fontSize: 11, color: dest === o.id ? '#fff' : th.textDim }}>{o.sub}</Text>
                      </View>
                    ))}
                </ScrollView>
              </View>
            </Row>
            {printer?.message ? <Row th={th} label=""><Text style={{ fontSize: 11, color: th.textDim }}>{printer.message}</Text></Row> : null}
            <Row th={th} label={t('print.copies')}><Stepper value={copies} min={1} max={99} onChange={setCopies} /></Row>
            <Row th={th} label={t('print.pages')}>
              <Segmented value={range} onChange={setRange} options={[['all', t('print.allPages', { count: n })], ['some', t('print.range')]]} />
              {range === 'some' && <TextInput value={pagesText} onChange={setPagesText} placeholder="1-3, 5" style={{ width: 110, height: 24 }} />}
            </Row>
            {dest !== PDF_DEST && (
              <Row th={th} label={t('print.color')}>
                {hasColor ? <Segmented value={color} onChange={setColor} options={[['color', t('print.colorOn')], ['monochrome', t('print.bw')]]} />
                  : <Text style={{ fontSize: 12, color: th.textDim }}>{t('print.bwOnly')}</Text>}
              </Row>
            )}
            {dest !== PDF_DEST && hasDuplex && (
              <Row th={th} label={t('print.duplex')}>
                <Segmented value={duplex} onChange={setDuplex} options={[['one-sided', t('print.oneSided')], ['two-sided-long-edge', t('print.longEdge')], ['two-sided-short-edge', t('print.shortEdge')]]} />
              </Row>
            )}
            <Row th={th} label={t('print.paper')}>
              <Segmented value={paper} onChange={setPaper} options={PAPERS.map((k) => [k, t(`print.paper.${k}`)])} />
            </Row>
            <View style={{ flex: 1 }} />
            {error ? <Text style={{ fontSize: 12, color: '#ff453a' }}>{error}</Text> : null}
            {badPages ? <Text style={{ fontSize: 12, color: '#ff9f0a' }}>{t('print.badPages')}</Text> : null}
            <View style={{ flexDirection: 'row', justifyContent: 'flex-end', gap: 8, marginTop: 6 }}>
              <Button label={t('print.cancel')} onClick={() => finish(null)} />
              <Button primary label={busy ? t('print.sending') : dest === PDF_DEST ? t('print.save') : t('print.print')} onClick={() => go()} />
            </View>
          </View>}
        </View>
      </View>
    </View>
  );
}

export function PrintDialog() {
  const req = useStore(printRequest);
  return useMemo(() => (req ? <Dialog req={req} /> : null), [req]);
}
