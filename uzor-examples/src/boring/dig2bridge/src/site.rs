//! Opt-in browsing, with a separate restricted mode for repeatable test runs.
use super::*;
use tokio::time::sleep;

pub fn public()->bool{
    std::env::var("UZOR_BORING_MEDIA_SITES").is_ok_and(|s|s=="public")
}
fn internet(ip:std::net::IpAddr)->bool{
    use std::net::IpAddr::*;
    match ip{
        V4(v)=>{
            let [a,b,_,_]=v.octets();
            a!=0&&a<224&&!v.is_loopback()&&!v.is_private()&&!v.is_link_local()&&!v.is_documentation()
                &&!(a==100&&(64..128).contains(&b))&&!(a==198&&(18..=19).contains(&b))&&!(a==192&&b==0)
        }
        V6(v)=>(v.segments()[0]&0xe000)==0x2000&&v.segments()[..2]!=[0x2001,0xdb8],
    }
}
fn destination(raw:&str)->Option<url::Url>{
    let url=url::Url::parse(raw).ok()?;
    if !matches!(url.scheme(),"http"|"https")||!url.username().is_empty()||url.password().is_some(){return None}
    match url.host()?{
        url::Host::Domain(s)=>{
            let s=s.trim_end_matches('.');
            if !s.contains('.')||[".local",".localhost",".internal",".lan",".home",".arpa"].iter().any(|e|s.ends_with(e)){return None}
        }
        url::Host::Ipv4(v) if !internet(v.into())=>return None,
        url::Host::Ipv6(v) if !internet(v.into())=>return None,
        _=>{}
    }
    Some(url)
}
async fn public_request(raw:&str,seen:&mut std::collections::HashSet<String>)->bool{
    let Some(url)=destination(raw)else{return false};
    let Some(url::Host::Domain(name))=url.host()else{return true};
    if seen.contains(name){return true}
    let Ok(Ok(mut addresses))=timeout(Duration::from_secs(4),tokio::net::lookup_host((name,443))).await else{return false};
    let mut found=false;
    for addr in &mut addresses{
        if !internet(addr.ip()){return false}
        found=true;
    }
    if found&&seen.len()<256{seen.insert(name.to_owned());}
    found
}
pub fn sites() -> Vec<String> {
    std::env::var("UZOR_BORING_MEDIA_SITES").unwrap_or_default().split(',')
        .map(|s|s.trim().to_ascii_lowercase())
        .filter(|s|s.len()<=253&&s.contains('.')&&s.split('.').all(|part|
            !part.is_empty()&&part.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-')))
        .filter(|s|s.rsplit('.').next().is_some_and(|s|s.bytes().all(|c|c.is_ascii_alphabetic())))
        .take(32).collect()
}
pub fn permitted(url:&str,sites:&[String])->bool {
    if public(){return destination(url).is_some()}
    let Some(rest)=url.strip_prefix("https://") else{return false};
    let host=rest.split(['/', '?', '#']).next().unwrap_or_default();
    !url.contains(['\\','\n','\r'])&&sites.iter().any(|s|host.eq_ignore_ascii_case(s))
}

pub async fn open(page:&CdpSession,url:&str,allowed:Vec<String>)->Result<()> {
    if !permitted(url,&allowed){return Err("hostname outside the supplied site list".into())}
    page.call("Page.enable",None).await?;
    page.call("Network.setBypassServiceWorker",Some(json!({"bypass":true}))).await?;
    let open_web=public();
    let mut denied=vec!["file://*","ws://*","wss://*","ftp://*"];
    if !open_web{denied.push("http://*");}
    page.call("Network.setBlockedURLs",Some(json!({"urls":denied}))).await?;
    page.client().root_session().call("Browser.setDownloadBehavior",Some(json!({"behavior":"deny"}))).await?;
    let hosts=if open_web{"null".into()}else{serde_json::to_string(&allowed)?};
    let mut rx=page.client().subscribe();
    let target=page.clone();
    tokio::spawn(async move{
        let mut seen=std::collections::HashSet::new();
        while let Ok(event)=rx.recv().await {
            if event.session_id.as_deref()!=target.session_id(){continue}
            if event.method=="Page.javascriptDialogOpening"{
                let _=target.call("Page.handleJavaScriptDialog",Some(json!({"accept":false}))).await;
            }
            if event.method!="Fetch.requestPaused"{continue}
            let Some(p)=event.params else{continue};
            let req=&p["request"];
            let raw=req["url"].as_str().unwrap_or_default();
            let allow=matches!(req["method"].as_str(),Some("GET"|"HEAD"))&&
                if open_web{public_request(raw,&mut seen).await}else{permitted(raw,&allowed)};
            let (method,args)=if allow{
                ("Fetch.continueRequest",json!({"requestId":p["requestId"]}))
            }else{
                let why=if p["resourceType"]=="Document"{"Aborted"}else{"BlockedByClient"};
                ("Fetch.failRequest",json!({"requestId":p["requestId"],"errorReason":why}))
            };
            let _=target.call(method,Some(args)).await;
        }
    });
    page.call("Fetch.enable",Some(json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}))).await?;
    // Keep a blocked link from replacing the current page with a network error.
    // This is a UX guard. The independent Fetch check also covers redirects.
    let guard=r#"document.addEventListener('click',e=>{
        window.uzorDenied=false
        const a=e.target.closest?.('a[href]')
        if(!a)return
        const u=new URL(a.href,location.href)
        const hosts=HOSTS
        if(!['http:','https:'].includes(u.protocol)||u.username||u.password||
            (hosts&&(u.protocol!=='https:'||u.port||!hosts.includes(u.hostname)))){
            e.preventDefault()
            window.uzorDenied=true
        }else if(a.target==='_blank')a.target='_self'
    },true)"#.replace("HOSTS",&hosts);
    page.call("Page.addScriptToEvaluateOnNewDocument",Some(json!({"worldName":"uzor-map","source":guard}))).await?;
    let receipt=page.call("Page.navigate",Some(json!({"url":url}))).await?;
    if let Some(reason)=receipt["errorText"].as_str(){return Err(format!("navigation failed {reason}").into())}
    Ok(())
}

pub async fn navigate(page:&CdpSession,direction:i64)->Result<()> {
    if direction==0{
        page.call("Page.reload",None).await?;
    }else{
        let history=page.call("Page.getNavigationHistory",None).await?;
        let pos=history["currentIndex"].as_i64().unwrap_or_default()+direction.signum();
        if pos<0{return Ok(())}
        let entry=&history["entries"][pos as usize];
        if entry["url"].as_str().is_some_and(|v|permitted(v,&sites())){
            page.call("Page.navigateToHistoryEntry",Some(json!({"entryId":entry["id"]}))).await?;
        }
    }
    Ok(())
}

async fn inspect(page:&CdpSession)->Result<Value>{
    let tree=page.call("Page.getFrameTree",None).await?;
    let frame=&tree["frameTree"]["frame"];
    if !frame["url"].as_str().is_some_and(|s|permitted(s,&sites())){return Err("unavailable page".into())}
    let world=page.call("Page.createIsolatedWorld",Some(json!({"frameId":frame["id"],"worldName":"uzor-map"}))).await?;
    let reply=page.call("Runtime.evaluate",Some(json!({"contextId":world["executionContextId"],
        "expression":include_str!("site.js"),"returnByValue":true,"awaitPromise":true}))).await?;
    if !reply["result"]["value"].is_object(){return Err("navigation in progress".into())}
    Ok(reply["result"]["value"].clone())
}

/// Revisit only the chosen page. Replaying a whole history can repeat effects.
pub async fn visit(page:&CdpSession,mark:&Value)->Result<()>{
    let url=mark["url"].as_str().filter(|s|permitted(s,&sites())).ok_or("invalid bookmark")?;
    let receipt=page.call("Page.navigate",Some(json!({"url":url}))).await?;
    if receipt["errorText"].is_string(){return Err("page unavailable".into())}
    Ok(())
}
pub async fn restore(page:&CdpSession,mark:&Value)->Result<Value>{
    let x=mark["x"].as_u64().unwrap_or(0).min(u32::MAX as u64);
    let y=mark["y"].as_u64().unwrap_or(0).min(u32::MAX as u64);
    // The initial observation has already waited for the document. Allow
    // delayed fonts and images to lay out before clamping to the final size.
    let tree=page.call("Page.getFrameTree",None).await?;
    let frame=&tree["frameTree"]["frame"];
    if !frame["url"].as_str().is_some_and(|s|permitted(s,&sites())){return Err("unavailable page".into())}
    let world=page.call("Page.createIsolatedWorld",Some(json!({"frameId":frame["id"],"worldName":"uzor-map"}))).await?;
    let script=format!(r#"(async()=>{{
        const wait=t=>new Promise(resolve=>setTimeout(resolve,t));
        const layout=()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
        await Promise.race([wait(1200),new Promise(resolve=>{{
            if(document.readyState==='complete')resolve();
            else addEventListener('load',resolve,{{once:true}});
        }})]);
        await Promise.race([wait(1200),document.fonts.ready]);
        let stable=0;
        for(let i=0;i<24 && stable<3;i++){{
            const before=document.documentElement.scrollHeight;
            window.scrollTo({{left:{x},top:{y},behavior:'instant'}});
            await layout();
            await wait(35);
            if(Math.round(scrollY)==={y}&&Math.round(scrollX)==={x}&&
               before===document.documentElement.scrollHeight&&document.fonts.status==='loaded')stable++;
            else stable=0;
        }}
        window.scrollTo({{left:{x},top:{y},behavior:'instant'}});
    }})()"#);
    page.call("Runtime.evaluate",Some(json!({"contextId":world["executionContextId"],
        "expression":script,"awaitPromise":true}))).await?;
    observe(page,false).await
}

pub async fn observe(page:&CdpSession,after_navigation:bool)->Result<Value>{
    if after_navigation{sleep(Duration::from_millis(220)).await;}
    let mut last=None;
    for _ in 0..45{
        if let Ok(row)=inspect(page).await{
            let done=row["state"]["ready"]==true;
            last=Some(row);
            if done{break}
        }
        sleep(Duration::from_millis(70)).await;
    }
    let mut row=last.ok_or("no page")?;
    let h=page.call("Page.getNavigationHistory",None).await?;
    let i=h["currentIndex"].as_u64().unwrap_or(0) as usize;
    let allowed=sites();
    let valid=|j|h["entries"][j as usize]["url"].as_str().is_some_and(|url|permitted(url,&allowed));
    row["state"]["back"]=json!(i>0&&valid(i-1));
    row["state"]["forward"]=json!(valid(i+1));
    row["state"]["index"]=json!(i);
    // Private to the native host. Telemetry still reports origin and path only.
    if valid(i){row["address"]=h["entries"][i]["url"].clone();}
    Ok(row)
}
