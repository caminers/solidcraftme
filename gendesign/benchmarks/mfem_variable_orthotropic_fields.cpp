// Independent axis-aligned orthotropic Hex8 reference on identical explicit mesh/loads/restraints.
// External benchmark only; MFEM is not linked into the Rust application.
#include "mfem.hpp"
#include <fstream>
#include <iomanip>
#include <iostream>
#include <vector>
#include <cmath>
struct C {int node,axis;double value;};
struct F {int node;double value[3];};
// Form the fourth-order rotated tensor directly from engineering constants.
// The material is synthetic and the mesh is not geometrically qualified.
class OrthotropicIntegrator : public mfem::BilinearFormIntegrator {
 double C[3][3][3][3]{};
 public:
 OrthotropicIntegrator(const double R[3][3], const double E[3], const double G[3], const double nu[3]) {
  mfem::DenseMatrix S(3),D(3);S=0.;for(int i=0;i<3;i++)S(i,i)=1/E[i];
  S(0,1)=S(1,0)=-nu[0]/E[0]; S(1,2)=S(2,1)=-nu[1]/E[1]; S(2,0)=S(0,2)=-nu[2]/E[2];
  mfem::CalcInverse(S,D);double local[3][3][3][3]{};
  for(int i=0;i<3;i++)for(int j=0;j<3;j++)local[i][i][j][j]=D(i,j);
  const int a[3]={0,1,2},b[3]={1,2,0};
  for(int p=0;p<3;p++){int i=a[p],j=b[p];local[i][j][i][j]=local[i][j][j][i]=local[j][i][i][j]=local[j][i][j][i]=G[p];}
  for(int i=0;i<3;i++)for(int j=0;j<3;j++)for(int k=0;k<3;k++)for(int l=0;l<3;l++)
   for(int p=0;p<3;p++)for(int q=0;q<3;q++)for(int r=0;r<3;r++)for(int t=0;t<3;t++) C[i][j][k][l]+=R[i][p]*R[j][q]*R[k][r]*R[l][t]*local[p][q][r][t];
 }
 void Stress(const mfem::DenseMatrix &grad, double out[6]) const {
  double sigma[3][3]{};
  for(int i=0;i<3;i++)for(int j=0;j<3;j++)for(int k=0;k<3;k++)for(int l=0;l<3;l++) sigma[i][j]+=C[i][j][k][l]*grad(k,l);
  out[0]=sigma[0][0];out[1]=sigma[1][1];out[2]=sigma[2][2];out[3]=sigma[0][1];out[4]=sigma[1][2];out[5]=sigma[2][0];
 }
 void AssembleElementMatrix(const mfem::FiniteElement &el,mfem::ElementTransformation &T,mfem::DenseMatrix &A) override {
  int n=el.GetDof();A.SetSize(3*n);A=0.;mfem::DenseMatrix deriv(n,3),grad(n,3);
  const mfem::IntegrationRule &rule=mfem::IntRules.Get(el.GetGeomType(),2);
  for(int z=0;z<rule.GetNPoints();z++){const auto &ip=rule.IntPoint(z);T.SetIntPoint(&ip);el.CalcDShape(ip,deriv);mfem::Mult(deriv,T.InverseJacobian(),grad);double w=ip.weight*T.Weight();
   for(int a=0;a<3;a++)for(int b=0;b<3;b++)for(int i=0;i<n;i++)for(int j=0;j<n;j++)for(int k=0;k<3;k++)for(int l=0;l<3;l++) A(a*n+i,b*n+j)+=w*grad(i,k)*C[a][k][b][l]*grad(j,l);
  }
 }
};
int main(int argc,char**argv){
    if(argc!=5)return 2;std::ifstream rotation_file(argv[4]);double E[3],G[3],nu[3],R[3][3];for(double &v:E)if(!(rotation_file>>v)||!std::isfinite(v)||v<=0)return 2;for(double &v:G)if(!(rotation_file>>v)||!std::isfinite(v)||v<=0)return 2;for(double &v:nu)if(!(rotation_file>>v)||!std::isfinite(v))return 2;for(auto &r:R)for(double &v:r)if(!(rotation_file>>v)||!std::isfinite(v))return 2;
    for(int i=0;i<3;i++)for(int j=0;j<3;j++){double sum=0;for(int k=0;k<3;k++)sum+=R[k][i]*R[k][j];if(std::abs(sum-(i==j?1.:0.))>1e-12)return 2;}
    double determinant=R[0][0]*(R[1][1]*R[2][2]-R[1][2]*R[2][1])-R[0][1]*(R[1][0]*R[2][2]-R[1][2]*R[2][0])+R[0][2]*(R[1][0]*R[2][1]-R[1][1]*R[2][0]);if(std::abs(determinant-1)>1e-12)return 2;
    std::ifstream in(argv[1]);int nv,ne,nc,nf;if(!(in>>nv>>ne>>nc>>nf)||nv<4||ne<1||nc<0||nf<0)return 2;
    mfem::Mesh mesh(3,nv,ne);for(int i=0;i<nv;i++){double x,y,z;in>>x>>y>>z;mesh.AddVertex(x,y,z);}for(int i=0;i<ne;i++){int v[8];for(int &n:v)in>>n;mesh.AddHex(v,1);}mesh.FinalizeTopology();mesh.Finalize(true,true);
    std::vector<C> cs(nc);for(auto &c:cs)in>>c.node>>c.axis>>c.value;std::vector<F> fs(nf);for(auto &f:fs)in>>f.node>>f.value[0]>>f.value[1]>>f.value[2];if(!in)return 2;
    mfem::H1_FECollection fec(1,3);mfem::FiniteElementSpace space(&mesh,&fec,3);mfem::Array<int> essential,vdofs;
    mfem::GridFunction u(&space);u=0.0;for(const auto &c:cs){space.GetVertexVDofs(c.node,vdofs);if(vdofs.Size()!=3||c.axis<0||c.axis>2)return 2;essential.Append(vdofs[c.axis]);u[vdofs[c.axis]]=c.value;}essential.Sort();essential.Unique();
    mfem::LinearForm load(&space);load=0.0;for(const auto &f:fs){space.GetVertexVDofs(f.node,vdofs);for(int i=0;i<3;i++)load[vdofs[i]]+=f.value[i];}
    mfem::BilinearForm form(&space);auto *material=new OrthotropicIntegrator(R,E,G,nu);form.AddDomainIntegrator(material);form.Assemble();
    mfem::SparseMatrix A;mfem::Vector b,x;form.FormLinearSystem(essential,u,load,A,x,b);mfem::GSSmoother pre(A);mfem::CGSolver cg;cg.SetOperator(A);cg.SetPreconditioner(pre);cg.SetRelTol(1e-10);cg.SetAbsTol(0.0);cg.SetMaxIter(20000);cg.SetPrintLevel(0);cg.Mult(b,x);if(!cg.GetConverged())return 1;
    mfem::Vector residual(b.Size());A.Mult(x,residual);residual-=b;const double relative=residual.Norml2()/b.Norml2();form.RecoverFEMSolution(x,load,u);
    std::ofstream displacement(argv[2]);displacement<<std::setprecision(17);for(int n=0;n<nv;n++){space.GetVertexVDofs(n,vdofs);displacement<<u[vdofs[0]]<<" "<<u[vdofs[1]]<<" "<<u[vdofs[2]]<<"\n";}
    std::ofstream fields(argv[3]); if (!fields) return 2; fields << std::setprecision(17);
    const double q[2]={0.5-0.5/std::sqrt(3.0),0.5+0.5/std::sqrt(3.0)};
    for(int e=0;e<ne;e++) {
      auto *T=mesh.GetElementTransformation(e); if(!T)return 2;
      for(double xq:q)for(double yq:q)for(double zq:q) {
        mfem::IntegrationPoint ip;ip.Set3(xq,yq,zq);T->SetIntPoint(&ip);mfem::DenseMatrix g;u.GetVectorGradient(*T,g);
        if(g.Height()!=3 || g.Width()!=3)return 2;
        const double strain[6]={g(0,0),g(1,1),g(2,2),g(0,1)+g(1,0),g(1,2)+g(2,1),g(2,0)+g(0,2)};
        double stress[6];material->Stress(g,stress);
        for(double v:strain)fields<<v<<" ";for(int i=0;i<6;i++)fields<<stress[i]<<(i==5?'\n':' ');
      }
    }
    if(!fields)return 2;
    std::cout<<std::setprecision(17)<<"{\"fixture\":\"rotated_orthotropic_hex_research_only\",\"applied_work_j\":"<<(load*u)<<",\"free_relative_residual\":"<<relative<<",\"iterations\":"<<cg.GetNumIterations()<<"}\n";return relative<=1e-8?0:1;
}
