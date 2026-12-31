use std::{env,fs::{self,OpenOptions},io::{Read,Write},path::{Path,PathBuf},process::{Child,Command,ExitStatus,Stdio},thread,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
#[cfg(windows)] use std::os::windows::process::CommandExt;
const NW:u32=0x08000000;
const CURL:&str="C:\\Windows\\System32\\curl.exe";
const SSH:&str="C:\\Windows\\System32\\OpenSSH\\ssh.exe";
const URL:&str="http://127.0.0.1:19121/api/status";
const SDIR:&str="pilot-state";
const SFILE:&str="state.txt";
const MAXSTATE:usize=128;
const PREFIX:u64=0x0a1b2c3d4e5f;
#[derive(Clone,Debug,PartialEq,Default)]
struct State{minute:u64,c:[u8;4],inc:[bool;4]}
struct Cfg{comp:String,inbox:String,py:String,bot:String,user:String,a2:String,a3:String,a4:String}
fn host_from_minute(m:u64)->usize{(m%4)as usize}
fn host_name(h:usize)->&'static str{match h{0=>"One",1=>"Two",2=>"Three",_=>"Four"}}
fn make_id(m:u64,h:usize)->String{format!("{:012x}{:016x}{:04x}",PREFIX,m,h as u16+1)}
fn parse_status(b:&[u8])->bool{b==b"200"}
fn decide(st:&State,minute:u64)->Result<Option<usize>,()>{
 if minute<st.minute{Err(())}else if minute==st.minute{Ok(None)}else{Ok(Some(host_from_minute(minute)))}
}
fn apply_check(st:&mut State,h:usize,ok:bool)->bool{
 if ok{st.c[h]=0;st.inc[h]=false;false}else{
  if st.c[h]<2{st.c[h]+=1;}
  if st.c[h]==2&&!st.inc[h]{st.inc[h]=true;true}else{false}
 }
}
fn parse_state(s:&str)->Result<State,()>{
 if s.len()>MAXSTATE{return Err(());}
 let p:Vec<&str>=s.split(';').collect();
 let n=match (p.first().copied(),p.len()){(Some("v1"),8)=>3,(Some("v2"),10)=>4,_=>return Err(())};
 let minute=p[1].parse::<u64>().map_err(|_|())?;
 let mut c=[0u8;4];let mut inc=[false;4];
 for i in 0..n{c[i]=p[2+i].parse::<u8>().map_err(|_|())?;if c[i]>2{return Err(());}}
 for i in 0..n{let v=p[2+n+i].parse::<u8>().map_err(|_|())?;if v>1{return Err(());}inc[i]=v==1;if inc[i]!=(c[i]==2){return Err(());}}
 Ok(State{minute,c,inc})
}
fn format_state(st:&State)->String{format!("v2;{};{};{};{};{};{};{};{};{}",st.minute,st.c[0],st.c[1],st.c[2],st.c[3],st.inc[0]as u8,st.inc[1]as u8,st.inc[2]as u8,st.inc[3]as u8)}
fn read_state(p:&Path)->Result<State,()>{
 match fs::metadata(p){
  Ok(m)=>{if m.len()>MAXSTATE as u64{return Err(());}let s=fs::read_to_string(p).map_err(|_|())?;parse_state(&s)}
  Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok(State::default()),
  Err(_)=>Err(())
 }
}
fn save_state(p:&Path,st:&State)->Result<(),()>{
 let tmp=p.with_file_name(format!("state.tmp.{}.{}",std::process::id(),st.minute));
 let mut f=OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|_|())?;
 f.write_all(format_state(st).as_bytes()).map_err(|_|())?;
 f.sync_all().map_err(|_|())?;drop(f);
 fs::rename(&tmp,p).map_err(|_|())?;Ok(())
}
fn spawn(mut c:Command,cap:bool)->Result<Child,()>{
 c.stdin(Stdio::null()).stderr(Stdio::null());
 if cap{c.stdout(Stdio::piped());}else{c.stdout(Stdio::null());}
 #[cfg(windows)]{c.creation_flags(NW);}
 c.spawn().map_err(|_|())
}
fn wait_child(c:&mut Child,t:Duration)->Result<ExitStatus,()>{
 let start=Instant::now();
 loop{
  match c.try_wait(){
   Ok(Some(st))=>return Ok(st),
   Ok(None)=>{if start.elapsed()>=t{let _=c.kill();let _=c.wait();return Err(());}thread::sleep(Duration::from_millis(25));}
   Err(_)=>{let _=c.kill();let _=c.wait();return Err(());}
  }
 }
}
fn run_capture(c:Command,t:Duration)->Result<Vec<u8>,()>{
 let mut ch=spawn(c,true)?;let st=wait_child(&mut ch,t)?;if !st.success(){return Err(());}
 let mut out=Vec::new();
 if let Some(s)=ch.stdout.take(){let mut r=s.take(8);let _=r.read_to_end(&mut out);}
 Ok(out)
}
fn run_quiet(c:Command,t:Duration)->Result<(),()>{
 let mut ch=spawn(c,false)?;let st=wait_child(&mut ch,t)?;if st.success(){Ok(())}else{Err(())}
}
fn req(k:&str)->Result<String,()>{let v=env::var(k).map_err(|_|())?;if v.is_empty(){Err(())}else{Ok(v)}}
fn valid_alias(s:&str)->bool{!s.is_empty()&&s.len()<=32&&!s.starts_with('-')&&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')}
fn load_cfg()->Result<Cfg,()>{
 let comp=req("OMH_EXPECT_COMPUTERNAME")?;let inbox=req("OMH_EXPECT_INBOX")?;
 let py=req("OMH_PYTHON")?;let bot=req("OMH_NOTIFIER")?;let user=req("OMH_SLACK_USER")?;
 let a2=req("OMH_SSH_ALIAS_TWO")?;let a3=req("OMH_SSH_ALIAS_THREE")?;let a4=req("OMH_SSH_ALIAS_FOUR")?;
 if !Path::new(&inbox).is_absolute()||!Path::new(&py).is_absolute()||!Path::new(&bot).is_absolute(){return Err(());}
 if !valid_alias(&a2)||!valid_alias(&a3)||!valid_alias(&a4){return Err(());}
 if !user.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){return Err(());}
 Ok(Cfg{comp,inbox,py,bot,user,a2,a3,a4})
}
fn alias_for(h:usize,cfg:Option<&Cfg>)->Result<String,()>{
 let s=if let Some(c)=cfg{match h{1=>c.a2.clone(),3=>c.a4.clone(),_=>c.a3.clone()}}else{req(match h{1=>"OMH_SSH_ALIAS_TWO",3=>"OMH_SSH_ALIAS_FOUR",_=>"OMH_SSH_ALIAS_THREE"})?};
 if !valid_alias(&s){return Err(());}Ok(s)
}
fn status_cmd(h:usize,cfg:Option<&Cfg>)->Result<Command,()>{
 if h==0{let mut c=Command::new(CURL);c.args(["-fsS","--max-time","3","-o","NUL","-w","%{http_code}",URL]);Ok(c)}else{
  let a=alias_for(h,cfg)?;
  let remote=format!("curl.exe -fsS --max-time 3 -o NUL -w \"%{{http_code}}\" {}",URL);
  let mut c=Command::new(SSH);
  c.args(["-o","BatchMode=yes","-o","StrictHostKeyChecking=yes","-o","ConnectTimeout=5",a.as_str(),remote.as_str()]);
  Ok(c)
 }
}
fn probe(h:usize,cfg:Option<&Cfg>)->bool{
 match status_cmd(h,cfg){Ok(c)=>match run_capture(c,Duration::from_secs(10)){Ok(b)=>parse_status(&b),Err(_)=>false},Err(_)=>false}
}
fn notify_args(cfg:&Cfg,id:&str)->Vec<String>{
 vec!["-B".into(),cfg.bot.clone(),"--mode".into(),"marker".into(),"--marker".into(),"COMPLETION".into(),"--job-id".into(),id.into(),"--expected-user-id".into(),cfg.user.clone()]
}
fn notify(cfg:&Cfg,id:&str)->bool{
 let mut c=Command::new(&cfg.py);c.args(notify_args(cfg,id));run_quiet(c,Duration::from_secs(18)).is_ok()
}
fn receipt(id:&str,h:usize,minute:u64)->Result<(),()>{
 let worker=host_name(h);
 let json=format!("{{\"id\":\"{}\",\"kind\":\"worker_health\",\"worker\":\"{}\",\"status\":\"unreachable\",\"consecutive_failures\":2,\"minute\":{}}}",id,worker,minute);
 let p=PathBuf::from(format!("{}.json",id));
 let mut f=OpenOptions::new().write(true).create_new(true).open(&p).map_err(|_|())?;
 f.write_all(json.as_bytes()).map_err(|_|())?;f.sync_all().map_err(|_|())?;Ok(())
}
fn unix_minute()->Result<u64,()>{Ok(SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|())?.as_secs()/60)}
fn live_guard(cfg:&Cfg)->Result<(),()>{
 let comp=env::var("COMPUTERNAME").map_err(|_|())?;
 if comp!=cfg.comp{return Err(());}
 let cwd=env::current_dir().map_err(|_|())?;
 if cwd!=Path::new(&cfg.inbox){return Err(());}Ok(())
}
fn live()->Result<(),()>{
 let cfg=load_cfg()?;live_guard(&cfg)?;
 let minute=unix_minute()?;let dir=Path::new(SDIR);fs::create_dir_all(dir).map_err(|_|())?;
 let path=dir.join(SFILE);let mut st=read_state(&path)?;
 let h=match decide(&st,minute)?{Some(h)=>h,None=>return Ok(())};
 let ok=probe(h,Some(&cfg));let opened=apply_check(&mut st,h,ok);st.minute=minute;
 save_state(&path,&st)?;
 if opened{let id=make_id(minute,h);receipt(&id,h,minute)?;if !notify(&cfg,&id){return Err(());}}
 Ok(())
}
fn main(){
 let a:Vec<String>=env::args().skip(1).collect();
 let r:Result<(),()>=if a.is_empty(){live()}else if a.len()==2&&a[0]=="--dry-run"{
  let h=match a[1].as_str(){"one"=>0,"two"=>1,"three"=>2,"four"=>3,_=>std::process::exit(2)};
  let ok=probe(h,None);println!("{}",if ok{"OK"}else{"UNREACHABLE"});Ok(())
 }else{Err(())};
 if r.is_err(){std::process::exit(1);}
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test] fn selection(){assert_eq!(host_from_minute(0),0);assert_eq!(host_from_minute(1),1);assert_eq!(host_from_minute(2),2);assert_eq!(host_from_minute(3),3);assert_eq!(host_from_minute(4),0);}
 #[test] fn four_and_migration(){
  let old=parse_state("v1;7;2;0;1;1;0;0").unwrap();
  assert_eq!(old,State{minute:7,c:[2,0,1,0],inc:[true,false,false,false]});
  let mut s=old;assert!(parse_state(&format_state(&s)).is_ok());
  assert!(!apply_check(&mut s,3,false));assert!(apply_check(&mut s,3,false));assert_eq!(parse_state(&format_state(&s)),Ok(s.clone()));
  assert_eq!(host_name(2),"Three");assert_eq!(host_name(3),"Four");
  let c=Cfg{comp:"x".into(),inbox:"C:\\x".into(),py:"C:\\p.exe".into(),bot:"C:\\b.py".into(),user:"U1".into(),a2:"nuc2".into(),a3:"nuc3".into(),a4:"nuc4".into()};
  assert_eq!(alias_for(1,Some(&c)),Ok("nuc2".into()));
  assert_eq!(alias_for(2,Some(&c)),Ok("nuc3".into()));
  assert_eq!(alias_for(3,Some(&c)),Ok("nuc4".into()));
  assert!(parse_state("v2;1;0;0;0;3;0;0;0;0").is_err());
 }
 #[test] fn status(){assert!(parse_status(b"200"));assert!(!parse_status(b"200\n"));assert!(!parse_status(b"20"));assert!(!parse_status(b"000"));}
 #[test] fn monotonic(){
  let s=State{minute:5,..Default::default()};
  assert_eq!(decide(&s,5),Ok(None));assert!(decide(&s,4).is_err());assert_eq!(decide(&s,6),Ok(Some(2)));assert_eq!(decide(&s,8),Ok(Some(0)));
 }
 #[test] fn incident_once(){
  let mut s=State::default();
  assert!(!apply_check(&mut s,0,false));assert!(apply_check(&mut s,0,false));
  assert!(!apply_check(&mut s,0,false));assert_eq!(s.c[0],2);assert!(s.inc[0]);
 }
 #[test] fn recovery_then_second(){
  let mut s=State::default();
  assert!(!apply_check(&mut s,1,false));assert!(apply_check(&mut s,1,false));
  assert!(!apply_check(&mut s,1,true));assert_eq!(s.c[1],0);assert!(!s.inc[1]);
  assert!(!apply_check(&mut s,1,false));assert!(apply_check(&mut s,1,false));
 }
 #[test] fn malformed(){
  assert!(parse_state("bad").is_err());
  assert!(parse_state("v1;1;3;0;0;0;0;0").is_err());
  assert!(parse_state("v1;1;0;0;0;1;0;0").is_err());
  assert!(parse_state("v1;1;2;0;0;0;0;0").is_err());
  assert!(parse_state(&format!("v1;{}","x".repeat(130))).is_err());
  let s=State{minute:7,c:[2,0,1,0],inc:[true,false,false,false]};
  assert_eq!(parse_state(&format_state(&s)),Ok(s));
 }
 #[test] fn bad_inputs(){
  assert!(valid_alias("nuc2"));assert!(valid_alias("nuc-3"));
  assert!(!valid_alias("-bad"));assert!(!valid_alias("Bad"));assert!(!valid_alias("a b"));assert!(!valid_alias(""));
  assert_eq!(make_id(1,0).len(),32);assert!(make_id(1,0).bytes().all(|b|b.is_ascii_hexdigit()||b.is_ascii_digit()));
 }
 #[test] fn notification_args(){
  let c=Cfg{comp:"x".into(),inbox:"C:\\x".into(),py:"C:\\p.exe".into(),bot:"C:\\b.py".into(),user:"U1".into(),a2:"nuc2".into(),a3:"nuc3".into(),a4:"nuc4".into()};
  let a=notify_args(&c,"abc123");
  assert_eq!(a[0],"-B");assert!(a.iter().any(|x|x=="abc123"));assert!(a.iter().any(|x|x=="U1"));
  assert!(a.iter().any(|x|x=="COMPLETION"));assert!(a.iter().any(|x|x=="marker"));
 }
}
